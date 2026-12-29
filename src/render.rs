use crate::font::{FontCache, FontFace, GlyphKey};
use crate::theme::Color;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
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
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    pub fn intersect(self, other: Rect) -> Rect {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

/// Backend-agnostic draw command shared by Vulkan GPU and `wl_shm` CPU fallback.
/// Coordinates are in logical pixels; the backend multiplies by `scale`.
#[derive(Clone, Debug)]
pub enum DrawCmd {
    PushClip(Rect),
    PopClip,
    Rect {
        rect: Rect,
        radius: f32,
        color: Color,
        alpha: f32,
        stroke: f32,
    },
    Shadow {
        rect: Rect,
        radius: f32,
        blur: f32,
        color: Color,
        alpha: f32,
    },
    /// Active indicator diamond gem (liuyue motif).
    Diamond {
        rect: Rect,
        color: Color,
        alpha: f32,
    },
    /// Crescent moon emblem (liuyue motif).
    Moon {
        rect: Rect,
        color: Color,
        alpha: f32,
    },
    Glyph {
        key: GlyphKey,
        x: f32,
        y: f32,
        color: Color,
        alpha: f32,
    },
}

pub struct Scene {
    pub bg: Color,
    pub cmds: Vec<DrawCmd>,
    pub scale: f32,
}

impl Scene {
    pub fn new(bg: Color, scale: f32) -> Self {
        Self {
            bg,
            cmds: Vec::with_capacity(2048),
            scale: scale.max(1.0),
        }
    }

    pub fn push_clip(&mut self, rect: Rect) {
        self.cmds.push(DrawCmd::PushClip(rect));
    }

    pub fn pop_clip(&mut self) {
        self.cmds.push(DrawCmd::PopClip);
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        self.fill_rounded(rect, 0.0, color, 1.0);
    }

    pub fn fill_rounded(&mut self, rect: Rect, radius: f32, color: Color, alpha: f32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || alpha <= 0.0 {
            return;
        }
        self.cmds.push(DrawCmd::Rect {
            rect,
            radius,
            color,
            alpha,
            stroke: 0.0,
        });
    }

    pub fn stroke_rounded(&mut self, rect: Rect, radius: f32, stroke: f32, color: Color, alpha: f32) {
        if rect.w <= 0.0 || rect.h <= 0.0 || alpha <= 0.0 {
            return;
        }
        self.cmds.push(DrawCmd::Rect {
            rect,
            radius,
            color,
            alpha,
            stroke: stroke.max(0.75),
        });
    }

    pub fn shadow(&mut self, rect: Rect, radius: f32, blur: f32, color: Color, alpha: f32) {
        self.cmds.push(DrawCmd::Shadow {
            rect,
            radius,
            blur,
            color,
            alpha,
        });
    }

    pub fn diamond(&mut self, rect: Rect, color: Color, alpha: f32) {
        self.cmds.push(DrawCmd::Diamond { rect, color, alpha });
    }

    pub fn moon(&mut self, rect: Rect, color: Color, alpha: f32) {
        self.cmds.push(DrawCmd::Moon { rect, color, alpha });
    }

    pub fn circle(&mut self, cx: f32, cy: f32, r: f32, color: Color) {
        self.fill_rounded(Rect::new(cx - r, cy - r, r * 2.0, r * 2.0), r, color, 1.0);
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
        let phys_size = (size_px * self.scale).round().clamp(8.0, 96.0);
        let key_size = phys_size as u16;
        let inv = 1.0 / self.scale;
        let mut pen_x = x;
        for ch in text.chars() {
            let g = fonts.glyph_mut(ch, phys_size, face);
            let adv = g.advance * inv;
            if g.width > 0 && g.height > 0 {
                self.cmds.push(DrawCmd::Glyph {
                    key: GlyphKey {
                        ch,
                        size_px: key_size,
                        face,
                    },
                    x: pen_x,
                    y,
                    color,
                    alpha: 1.0,
                });
            }
            pen_x += adv;
        }
        pen_x - x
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
        if max_w <= 0.0 {
            return;
        }
        let phys = (size_px * self.scale).round().clamp(8.0, 96.0);
        let inv = 1.0 / self.scale;
        if fonts.measure_text(text, phys, face) * inv <= max_w {
            self.text(fonts, x, y, text, size_px, color, face);
            return;
        }
        let ell_w = fonts.measure_text("…", phys, face) * inv;
        let limit = (max_w - ell_w).max(0.0);
        let mut out = String::new();
        let mut w = 0.0;
        for ch in text.chars() {
            let adv = fonts.glyph_mut(ch, phys, face).advance * inv;
            if w + adv > limit {
                break;
            }
            out.push(ch);
            w += adv;
        }
        out.push('…');
        self.text(fonts, x, y, &out, size_px, color, face);
    }

    pub fn measure_logical(&mut self, fonts: &mut FontCache, text: &str, size_px: f32, face: FontFace) -> f32 {
        let phys = (size_px * self.scale).round().clamp(8.0, 96.0);
        fonts.measure_text(text, phys, face) / self.scale
    }

    pub fn wrap_logical(
        &mut self,
        fonts: &mut FontCache,
        text: &str,
        max_w: f32,
        size_px: f32,
        face: FontFace,
    ) -> Vec<String> {
        let phys = (size_px * self.scale).round().clamp(8.0, 96.0);
        fonts.wrap_text(text, max_w * self.scale, phys, face)
    }
}
