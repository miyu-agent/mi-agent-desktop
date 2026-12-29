use std::os::fd::{AsFd, OwnedFd};

use memmap2::MmapMut;
use rustix::fs::{MemfdFlags, ftruncate, memfd_create};
use wayland_client::QueueHandle;
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_shm::{Format, WlShm};
use wayland_client::protocol::wl_shm_pool::WlShmPool;

use crate::font::FontCache;
use crate::render::{DrawCmd, Rect, Scene};
use crate::theme::Color;

struct ShmSlot {
    width: u32,
    height: u32,
    _fd: OwnedFd,
    mmap: MmapMut,
    pool: WlShmPool,
    buffer: WlBuffer,
    busy: bool,
}

impl ShmSlot {
    fn new<D>(shm: &WlShm, qh: &QueueHandle<D>, width: u32, height: u32, idx: usize) -> Result<Self, String>
    where
        D: wayland_client::Dispatch<WlShmPool, ()> + wayland_client::Dispatch<WlBuffer, usize> + 'static,
    {
        let stride = width.saturating_mul(4);
        let size = (stride as usize).saturating_mul(height as usize).max(4);
        let fd = memfd_create("litemiyu-shm-fallback", MemfdFlags::CLOEXEC)
            .map_err(|e| format!("memfd_create failed: {e}"))?;
        ftruncate(&fd, size as u64).map_err(|e| format!("ftruncate failed: {e}"))?;
        // SAFETY: fresh exclusive memfd sized to `size`.
        let mmap = unsafe { MmapMut::map_mut(&fd) }.map_err(|e| format!("mmap failed: {e}"))?;
        let pool = shm.create_pool(fd.as_fd(), size as i32, qh, ());
        let buffer = pool.create_buffer(0, width as i32, height as i32, stride as i32, Format::Xrgb8888, qh, idx);
        Ok(Self { width, height, _fd: fd, mmap, pool, buffer, busy: false })
    }

    fn pixels_mut(&mut self) -> &mut [u32] {
        let len = (self.width as usize).saturating_mul(self.height as usize);
        // SAFETY: page-aligned mmap with at least len*4 bytes.
        unsafe { std::slice::from_raw_parts_mut(self.mmap.as_mut_ptr().cast::<u32>(), len) }
    }
}

impl Drop for ShmSlot {
    fn drop(&mut self) {
        self.buffer.destroy();
        self.pool.destroy();
    }
}

/// Software fallback renderer consuming the exact same `Scene` display list as Vulkan.
#[derive(Default)]
pub struct ShmFallback {
    slots: [Option<ShmSlot>; 2],
}

impl ShmFallback {
    pub fn mark_released(&mut self, idx: usize) {
        if let Some(Some(s)) = self.slots.get_mut(idx) {
            s.busy = false;
        }
        if idx == 1
            && self.slots[1].as_ref().is_some_and(|s| !s.busy)
            && self.slots[0].as_ref().is_some_and(|s| !s.busy)
        {
            self.slots[1] = None;
        }
    }

    pub fn render<D>(
        &mut self,
        shm: &WlShm,
        qh: &QueueHandle<D>,
        width: u32,
        height: u32,
        scene: &Scene,
        fonts: &FontCache,
    ) -> Result<&WlBuffer, String>
    where
        D: wayland_client::Dispatch<WlShmPool, ()> + wayland_client::Dispatch<WlBuffer, usize> + 'static,
    {
        let width = width.max(1);
        let height = height.max(1);
        let chosen = if self.slots[0].as_ref().is_none_or(|s| !s.busy) { 0 } else { 1 };
        if self.slots[chosen].as_ref().is_none_or(|s| s.width != width || s.height != height) {
            self.slots[chosen] = Some(ShmSlot::new(shm, qh, width, height, chosen)?);
        }
        let slot = self.slots[chosen].as_mut().expect("slot exists");
        slot.busy = true;
        let pixels = slot.pixels_mut();
        rasterize_scene(pixels, width as i32, height as i32, scene, fonts);
        Ok(&slot.buffer)
    }
}

#[inline]
fn blend(dst: u32, src: Color, alpha: u32) -> u32 {
    if alpha >= 255 {
        return src.0;
    }
    if alpha == 0 {
        return dst;
    }
    let inv = 255 - alpha;
    let r = (u32::from(src.r()) * alpha + ((dst >> 16) & 0xFF) * inv + 127) / 255;
    let g = (u32::from(src.g()) * alpha + ((dst >> 8) & 0xFF) * inv + 127) / 255;
    let b = (u32::from(src.b()) * alpha + (dst & 0xFF) * inv + 127) / 255;
    (r << 16) | (g << 8) | b
}

pub fn rasterize_scene(pixels: &mut [u32], width: i32, height: i32, scene: &Scene, fonts: &FontCache) {
    pixels.fill(scene.bg.0);
    let s = scene.scale;
    let full = Rect::new(0.0, 0.0, width as f32, height as f32);
    let mut clips: Vec<Rect> = vec![full];

    for cmd in &scene.cmds {
        let clip = *clips.last().unwrap_or(&full);
        match cmd {
            DrawCmd::PushClip(r) => {
                let scaled = Rect::new(r.x * s, r.y * s, r.w * s, r.h * s);
                clips.push(clip.intersect(scaled));
            }
            DrawCmd::PopClip => {
                if clips.len() > 1 {
                    clips.pop();
                }
            }
            DrawCmd::Rect { rect, radius, color, alpha, stroke } => {
                let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
                let rad = (*radius * s).min(r.w * 0.5).min(r.h * 0.5).max(0.0);
                let bounds = r.intersect(clip);
                let x0 = bounds.x.floor() as i32;
                let y0 = bounds.y.floor() as i32;
                let x1 = bounds.right().ceil().min(width as f32) as i32;
                let y1 = bounds.bottom().ceil().min(height as f32) as i32;
                let cx = r.x + r.w * 0.5;
                let cy = r.y + r.h * 0.5;
                let hx = r.w * 0.5;
                let hy = r.h * 0.5;
                let sw = *stroke * s;
                let stride = width as usize;
                for py in y0..y1 {
                    let row = (py as usize) * stride;
                    for px in x0..x1 {
                        let qx = (px as f32 + 0.5 - cx).abs() - hx + rad;
                        let qy = (py as f32 + 0.5 - cy).abs() - hy + rad;
                        let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
                        let cov = if sw > 0.5 {
                            (1.0 - (d + sw * 0.5).abs() + sw * 0.5).clamp(0.0, 1.0)
                        } else {
                            (0.5 - d).clamp(0.0, 1.0)
                        };
                        let a = (cov * *alpha * 255.0).round() as u32;
                        if a > 0 {
                            let idx = row + (px as usize);
                            pixels[idx] = blend(pixels[idx], *color, a);
                        }
                    }
                }
            }
            DrawCmd::Shadow { rect, radius, blur, color, alpha } => {
                let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
                let b = (*blur * s).max(1.0);
                let pad = b * 1.5;
                let outer = Rect::new(r.x - pad, r.y - pad, r.w + pad * 2.0, r.h + pad * 2.0).intersect(clip);
                let rad = (*radius * s).min(r.w * 0.5).min(r.h * 0.5).max(0.0);
                let cx = r.x + r.w * 0.5;
                let cy = r.y + r.h * 0.5;
                let hx = r.w * 0.5;
                let hy = r.h * 0.5;
                let stride = width as usize;
                for py in (outer.y.floor() as i32)..(outer.bottom().ceil().min(height as f32) as i32) {
                    let row = (py as usize) * stride;
                    for px in (outer.x.floor() as i32)..(outer.right().ceil().min(width as f32) as i32) {
                        let qx = (px as f32 + 0.5 - cx).abs() - hx + rad;
                        let qy = (py as f32 + 0.5 - cy).abs() - hy + rad;
                        let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad;
                        let cov = (1.0 - (d / (b * 1.4)).clamp(0.0, 1.0)).powi(2);
                        let a = (cov * *alpha * 255.0).round() as u32;
                        if a > 0 {
                            pixels[row + px as usize] = blend(pixels[row + px as usize], *color, a);
                        }
                    }
                }
            }
            DrawCmd::Diamond { rect, color, alpha } => {
                let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
                let b = r.intersect(clip);
                let cx = r.x + r.w * 0.5;
                let cy = r.y + r.h * 0.5;
                let hx = (r.w * 0.5).max(1.0);
                let hy = (r.h * 0.5).max(1.0);
                let stride = width as usize;
                for py in (b.y.floor() as i32)..(b.bottom().ceil().min(height as f32) as i32) {
                    let row = (py as usize) * stride;
                    for px in (b.x.floor() as i32)..(b.right().ceil().min(width as f32) as i32) {
                        let dm = ((px as f32 + 0.5 - cx).abs() / hx + (py as f32 + 0.5 - cy).abs() / hy - 1.0)
                            * hx.min(hy)
                            * std::f32::consts::FRAC_1_SQRT_2;
                        let a = ((0.5 - dm).clamp(0.0, 1.0) * *alpha * 255.0).round() as u32;
                        if a > 0 {
                            pixels[row + px as usize] = blend(pixels[row + px as usize], *color, a);
                        }
                    }
                }
            }
            DrawCmd::Moon { rect, color, alpha } => {
                let r = Rect::new(rect.x * s, rect.y * s, rect.w * s, rect.h * s);
                let b = r.intersect(clip);
                let cx = r.x + r.w * 0.5;
                let cy = r.y + r.h * 0.5;
                let rad = r.w.min(r.h) * 0.5;
                let stride = width as usize;
                for py in (b.y.floor() as i32)..(b.bottom().ceil().min(height as f32) as i32) {
                    let row = (py as usize) * stride;
                    for px in (b.x.floor() as i32)..(b.right().ceil().min(width as f32) as i32) {
                        let fx = px as f32 + 0.5;
                        let fy = py as f32 + 0.5;
                        let d1 = (fx - cx).hypot(fy - cy) - rad;
                        let d2 = (fx - (cx + rad * 0.42)).hypot(fy - (cy - rad * 0.18)) - rad * 0.80;
                        let d = d1.max(-d2);
                        let a = ((0.5 - d).clamp(0.0, 1.0) * *alpha * 255.0).round() as u32;
                        if a > 0 {
                            pixels[row + px as usize] = blend(pixels[row + px as usize], *color, a);
                        }
                    }
                }
            }
            DrawCmd::Glyph { key, x, y, color, alpha } => {
                let Some(g) = fonts.get(key) else { continue };
                let gx = (*x * s).round() as i32 + i32::from(g.bearing_x);
                let gy = (*y * s).round() as i32 + i32::from(g.bearing_y);
                let gw = i32::from(g.width);
                let gh = i32::from(g.height);
                let x0 = gx.max(clip.x.floor() as i32);
                let y0 = gy.max(clip.y.floor() as i32);
                let x1 = (gx + gw).min(clip.right().ceil().min(width as f32) as i32);
                let y1 = (gy + gh).min(clip.bottom().ceil().min(height as f32) as i32);
                let stride = width as usize;
                for py in y0..y1 {
                    let sy = (py - gy) as usize;
                    let dst_row = (py as usize) * stride;
                    let src_row = sy * (gw as usize);
                    for px in x0..x1 {
                        let cov = g.alpha[src_row + (px - gx) as usize];
                        if cov > 0 {
                            let a = ((u32::from(cov) as f32) * *alpha).round() as u32;
                            pixels[dst_row + px as usize] = blend(pixels[dst_row + px as usize], *color, a);
                        }
                    }
                }
            }
        }
    }
}
