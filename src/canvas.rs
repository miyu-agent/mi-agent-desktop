use std::os::fd::{AsFd, OwnedFd};

use memmap2::MmapMut;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;

use crate::font::{FontCache, FontFace};
use crate::theme::Color;

#[derive(Clone, Copy, Debug, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }

    pub fn intersect(self, other: Self) -> Self {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        Self::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

pub fn text_y_centered(r: Rect, size_px: f32) -> f32 {
    r.y + (r.h - size_px * 1.18) * 0.5
}

struct ShmSlot {
    _fd: OwnedFd,
    _pool: WlShmPool,
    buffer: WlBuffer,
    mmap: MmapMut,
    width: u32,
    height: u32,
    busy: bool,
}

#[derive(Default)]
pub struct ShmSurface {
    slots: [Option<ShmSlot>; 2],
}

impl ShmSurface {
    pub fn mark_released(&mut self, idx: usize) {
        if let Some(Some(slot)) = self.slots.get_mut(idx) {
            slot.busy = false;
        }
    }

    pub fn acquire<'a, D>(
        &'a mut self,
        shm: &WlShm,
        qh: &QueueHandle<D>,
        width: u32,
        height: u32,
    ) -> Result<(&'a WlBuffer, &'a mut [u32]), String>
    where
        D: wayland_client::Dispatch<WlShmPool, ()> + wayland_client::Dispatch<WlBuffer, usize> + 'static,
    {
        let idx = if self.slots[0].as_ref().is_none_or(|s| !s.busy) { 0 } else { 1 };
        let need_new = self.slots[idx]
            .as_ref()
            .is_none_or(|s| s.width != width || s.height != height);
        if need_new {
            let stride = width * 4;
            let byte_len = (stride as usize) * (height as usize);
            let fd = memfd_create("litemiyu-shm", MemfdFlags::CLOEXEC)
                .map_err(|e| format!("memfd_create: {e}"))?;
            ftruncate(&fd, byte_len as u64).map_err(|e| format!("ftruncate: {e}"))?;
            // SAFETY: Private memfd sized to byte_len.
            let mmap = unsafe { MmapMut::map_mut(&fd) }.map_err(|e| format!("mmap: {e}"))?;
            let pool = shm.create_pool(fd.as_fd(), byte_len as i32, qh, ());
            let buffer = pool.create_buffer(0, width as i32, height as i32, stride as i32, Format::Xrgb8888, qh, idx);
            self.slots[idx] = Some(ShmSlot {
                _fd: fd,
                _pool: pool,
                buffer,
                mmap,
                width,
                height,
                busy: false,
            });
        }
        let slot = self.slots[idx].as_mut().unwrap();
        slot.busy = true;
        // SAFETY: mmap length is width * height * 4 and page-aligned.
        let pixels = unsafe {
            std::slice::from_raw_parts_mut(slot.mmap.as_mut_ptr().cast::<u32>(), (width * height) as usize)
        };
        Ok((&slot.buffer, pixels))
    }
}

/// Pure CPU immediate-mode 2D canvas operating directly on an Xrgb8888 pixel slice.
pub struct Canvas<'a> {
    pixels: &'a mut [u32],
    width: u32,
    height: u32,
    scale: f32,
    clips: Vec<Rect>,
}

impl<'a> Canvas<'a> {
    pub fn new(pixels: &'a mut [u32], width: u32, height: u32, scale: f32, bg: Color) -> Self {
        pixels.fill(bg.to_xrgb());
        Self {
            pixels,
            width,
            height,
            scale,
            clips: Vec::with_capacity(8),
        }
    }

    fn current_clip_phys(&self) -> Rect {
        let full = Rect::new(0.0, 0.0, self.width as f32, self.height as f32);
        self.clips.last().copied().unwrap_or(full)
    }

    pub fn push_clip(&mut self, logical: Rect) {
        let s = self.scale;
        let phys = Rect::new(logical.x * s, logical.y * s, logical.w * s, logical.h * s);
        let next = self.current_clip_phys().intersect(phys);
        self.clips.push(next);
    }

    pub fn pop_clip(&mut self) {
        self.clips.pop();
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.fill_rounded(rect, 0.0, color);
    }

    pub fn fill_rounded(&mut self, rect: Rect, radius: f32, color: Color) {
        let s = self.scale;
        let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
        let rad = (radius * s).min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        let clip = self.current_clip_phys();
        let b = r.intersect(clip);
        if b.w <= 0.0 || b.h <= 0.0 {
            return;
        }
        let x0 = b.x.floor().max(0.0) as usize;
        let y0 = b.y.floor().max(0.0) as usize;
        let x1 = b.right().ceil().min(self.width as f32) as usize;
        let y1 = b.bottom().ceil().min(self.height as f32) as usize;
        let stride = self.width as usize;

        if rad < 0.5 {
            let px_val = color.to_xrgb();
            for py in y0..y1 {
                let row = py * stride;
                self.pixels[row + x0..row + x1].fill(px_val);
            }
            return;
        }

        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let hx = r.w * 0.5 - rad;
        let hy = r.h * 0.5 - rad;
        let px_val = color.to_xrgb();

        for py in y0..y1 {
            let row = py * stride;
            let dy = (py as f32 + 0.5 - cy).abs() - hy;
            // Fast path for flat middle rows
            if dy <= 0.0 {
                let ix0 = (r.x.ceil().max(x0 as f32) as usize).min(x1);
                let ix1 = (r.right().floor().min(x1 as f32) as usize).max(ix0);
                self.pixels[row + ix0..row + ix1].fill(px_val);
                for px in x0..ix0 {
                    let dx = (px as f32 + 0.5 - cx).abs() - hx;
                    let d = dx.max(0.0) - rad;
                    let a = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u32;
                    if a > 0 {
                        self.pixels[row + px] = blend(self.pixels[row + px], color, a);
                    }
                }
                for px in ix1..x1 {
                    let dx = (px as f32 + 0.5 - cx).abs() - hx;
                    let d = dx.max(0.0) - rad;
                    let a = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u32;
                    if a > 0 {
                        self.pixels[row + px] = blend(self.pixels[row + px], color, a);
                    }
                }
                continue;
            }
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - hx;
                let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad;
                let a = ((0.5 - d).clamp(0.0, 1.0) * 255.0).round() as u32;
                if a >= 255 {
                    self.pixels[row + px] = px_val;
                } else if a > 0 {
                    self.pixels[row + px] = blend(self.pixels[row + px], color, a);
                }
            }
        }
    }

    pub fn stroke_rounded(&mut self, rect: Rect, radius: f32, thickness: f32, color: Color) {
        let s = self.scale;
        let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
        let rad = (radius * s).min(r.w * 0.5).min(r.h * 0.5).max(0.0);
        let thick = (thickness * s).max(1.0);
        let clip = self.current_clip_phys();
        let b = r.intersect(clip);
        if b.w <= 0.0 || b.h <= 0.0 {
            return;
        }
        let x0 = b.x.floor().max(0.0) as usize;
        let y0 = b.y.floor().max(0.0) as usize;
        let x1 = b.right().ceil().min(self.width as f32) as usize;
        let y1 = b.bottom().ceil().min(self.height as f32) as usize;
        let stride = self.width as usize;

        let cx = r.x + r.w * 0.5;
        let cy = r.y + r.h * 0.5;
        let hx = r.w * 0.5 - rad;
        let hy = r.h * 0.5 - rad;

        for py in y0..y1 {
            let row = py * stride;
            let dy = (py as f32 + 0.5 - cy).abs() - hy;
            for px in x0..x1 {
                let dx = (px as f32 + 0.5 - cx).abs() - hx;
                let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - rad;
                if d < -thick - 1.0 || d > 1.0 {
                    continue;
                }
                let outer = (0.5 - d).clamp(0.0, 1.0);
                let inner = (0.5 - (-d - thick)).clamp(0.0, 1.0);
                let cov = (outer - inner).clamp(0.0, 1.0);
                let a = (cov * 255.0).round() as u32;
                if a > 0 {
                    self.pixels[row + px] = blend(self.pixels[row + px], color, a);
                }
            }
        }
    }

    pub fn circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.fill_rounded(
            Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
            radius,
            color,
        );
    }

    pub fn measure(&self, fonts: &mut FontCache, text: &str, size_px: f32, face: FontFace) -> f32 {
        let phys = (size_px * self.scale).round().clamp(8.0, 96.0);
        fonts.measure(text, phys, face) / self.scale
    }

    pub fn wrap(&self, fonts: &mut FontCache, text: &str, max_w: f32, size_px: f32, face: FontFace) -> Vec<String> {
        let phys = (size_px * self.scale).round().clamp(8.0, 96.0);
        fonts.wrap(text, max_w * self.scale, phys, face)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        fonts: &mut FontCache,
        x: f32,
        y: f32,
        text: &str,
        size_px: f32,
        color: Color,
        face: FontFace,
    ) -> f32 {
        let s = self.scale;
        let phys_size = (size_px * s).round().clamp(8.0, 96.0);
        let clip = self.current_clip_phys();
        let stride = self.width as usize;
        let mut pen = x * s;
        let py_base = (y * s).round() as i32;

        for ch in text.chars() {
            let g = fonts.glyph(ch, phys_size, face);
            let adv = g.advance;
            if g.width > 0 && g.height > 0 {
                let gx = pen.round() as i32 + i32::from(g.bearing_x);
                let gy = py_base + i32::from(g.bearing_y);
                let gw = i32::from(g.width);
                let gh = i32::from(g.height);
                let cx0 = clip.x.floor() as i32;
                let cy0 = clip.y.floor() as i32;
                let cx1 = clip.right().ceil().min(self.width as f32) as i32;
                let cy1 = clip.bottom().ceil().min(self.height as f32) as i32;

                let x0 = gx.max(cx0);
                let y0 = gy.max(cy0);
                let x1 = (gx + gw).min(cx1);
                let y1 = (gy + gh).min(cy1);

                for py in y0..y1 {
                    let row = (py as usize) * stride;
                    let src_row = ((py - gy) as usize) * (g.width as usize);
                    for px in x0..x1 {
                        let a = u32::from(g.alpha[src_row + (px - gx) as usize]);
                        if a > 0 {
                            self.pixels[row + px as usize] = blend(self.pixels[row + px as usize], color, a);
                        }
                    }
                }
            }
            pen += adv;
        }
        (pen - x * s) / s
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_ellipsis(
        &mut self,
        fonts: &mut FontCache,
        x: f32,
        y: f32,
        max_w: f32,
        text: &str,
        size_px: f32,
        color: Color,
        face: FontFace,
    ) {
        if max_w <= 6.0 {
            return;
        }
        if self.measure(fonts, text, size_px, face) <= max_w {
            self.text(fonts, x, y, text, size_px, color, face);
            return;
        }
        let ell = "…";
        let ell_w = self.measure(fonts, ell, size_px, face);
        let budget = (max_w - ell_w).max(0.0);
        let mut out = String::new();
        let mut cur_w = 0.0;
        let phys = (size_px * self.scale).round().clamp(8.0, 96.0);
        for ch in text.chars() {
            let adv = fonts.glyph(ch, phys, face).advance / self.scale;
            if cur_w + adv > budget {
                break;
            }
            out.push(ch);
            cur_w += adv;
        }
        out.push('…');
        self.text(fonts, x, y, &out, size_px, color, face);
    }
}

#[inline]
fn blend(dst: u32, src: Color, alpha: u32) -> u32 {
    if alpha >= 255 {
        return src.to_xrgb();
    }
    let inv = 255 - alpha;
    let dr = (dst >> 16) & 0xff;
    let dg = (dst >> 8) & 0xff;
    let db = dst & 0xff;
    let r = (u32::from(src.r) * alpha + dr * inv + 127) / 255;
    let g = (u32::from(src.g) * alpha + dg * inv + 127) / 255;
    let b = (u32::from(src.b) * alpha + db * inv + 127) / 255;
    (r << 16) | (g << 8) | b
}
