use std::collections::HashMap;
use std::fs::File;
use std::path::Path;

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use memmap2::Mmap;

#[derive(Clone)]
pub struct CachedGlyph {
    pub width: u16,
    pub height: u16,
    pub bearing_x: i16,
    pub bearing_y: i16,
    pub advance: f32,
    pub alpha: Vec<u8>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FontFace {
    Sans,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    ch: char,
    size_px: u16,
    face: FontFace,
}

struct MappedFont {
    mmap: Mmap,
    index: u32,
}

impl MappedFont {
    fn open(candidates: &[(&str, u32)]) -> Option<Self> {
        for &(path, index) in candidates {
            if !Path::new(path).exists() {
                continue;
            }
            let Ok(file) = File::open(path) else { continue };
            // SAFETY: System font files are read-only immutable assets.
            let Ok(mmap) = (unsafe { Mmap::map(&file) }) else { continue };
            if FontRef::try_from_slice_and_index(&mmap, index).is_ok() {
                return Some(Self { mmap, index });
            }
        }
        None
    }

    fn as_ref(&self) -> Option<FontRef<'_>> {
        FontRef::try_from_slice_and_index(&self.mmap, self.index).ok()
    }
}

const LATIN_CANDIDATES: &[(&str, u32)] = &[
    ("/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf", 0),
    ("/usr/share/fonts/noto/NotoSans-Regular.ttf", 0),
    ("/usr/share/fonts/TTF/DejaVuSans.ttf", 0),
];

const CJK_CANDIDATES: &[(&str, u32)] = &[
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/Adwaita/AdwaitaSans-Regular.ttf", 0),
];

const MONO_CANDIDATES: &[(&str, u32)] = &[
    ("/usr/share/fonts/TTF/GoogleSansCodeNerdFont-Regular.ttf", 0),
    ("/usr/share/fonts/TTF/JetBrainsMono-Regular.ttf", 0),
    ("/usr/share/fonts/TTF/DejaVuSansMono.ttf", 0),
];

pub struct FontCache {
    latin: MappedFont,
    cjk: MappedFont,
    mono: MappedFont,
    glyphs: HashMap<GlyphKey, CachedGlyph>,
}

impl FontCache {
    pub fn load() -> Result<Self, String> {
        let latin = MappedFont::open(LATIN_CANDIDATES)
            .or_else(|| MappedFont::open(CJK_CANDIDATES))
            .ok_or_else(|| "未找到可用的西文字体".to_owned())?;
        let cjk = MappedFont::open(CJK_CANDIDATES)
            .or_else(|| MappedFont::open(LATIN_CANDIDATES))
            .ok_or_else(|| "未找到可用的中文字体".to_owned())?;
        let mono = MappedFont::open(MONO_CANDIDATES)
            .or_else(|| MappedFont::open(LATIN_CANDIDATES))
            .ok_or_else(|| "未找到可用的等宽字体".to_owned())?;
        Ok(Self {
            latin,
            cjk,
            mono,
            glyphs: HashMap::with_capacity(512),
        })
    }

    pub fn glyph(&mut self, ch: char, size_px: f32, face: FontFace) -> &CachedGlyph {
        let key = GlyphKey {
            ch,
            size_px: size_px.round().clamp(8.0, 96.0) as u16,
            face,
        };
        if !self.glyphs.contains_key(&key) {
            if self.glyphs.len() > 6000 {
                self.glyphs.clear();
            }
            let rendered = self.rasterize(key);
            self.glyphs.insert(key, rendered);
        }
        &self.glyphs[&key]
    }

    fn rasterize(&self, key: GlyphKey) -> CachedGlyph {
        let em_px = f32::from(key.size_px);
        let (p1, p2, p3) = match key.face {
            FontFace::Mono => (self.mono.as_ref(), self.cjk.as_ref(), self.latin.as_ref()),
            FontFace::Sans => {
                if key.ch.is_ascii() {
                    (self.latin.as_ref(), self.cjk.as_ref(), self.mono.as_ref())
                } else {
                    (self.cjk.as_ref(), self.latin.as_ref(), self.mono.as_ref())
                }
            }
        };

        let font = [p1.clone(), p2, p3]
            .into_iter()
            .flatten()
            .find(|ff| ff.glyph_id(key.ch).0 != 0)
            .or(p1);
        let Some(font) = font else {
            return CachedGlyph {
                width: 0,
                height: 0,
                bearing_x: 0,
                bearing_y: 0,
                advance: em_px * 0.5,
                alpha: Vec::new(),
            };
        };

        // True 1:1 CSS em-square scaling (ab_glyph's PxScale uses ascent - descent).
        let upm = font.units_per_em().unwrap_or(1000.0);
        let scale = PxScale::from(em_px * (font.height_unscaled() / upm));
        let scaled = font.as_scaled(scale);
        let gid = font.glyph_id(key.ch);
        let advance = scaled.h_advance(gid);

        // Shared baseline aligned to Adwaita Sans so Latin & CJK sit on the same line.
        let baseline = self
            .latin
            .as_ref()
            .map(|lf| {
                let l_upm = lf.units_per_em().unwrap_or(2048.0);
                let l_scale = PxScale::from(em_px * (lf.height_unscaled() / l_upm));
                lf.as_scaled(l_scale).ascent()
            })
            .unwrap_or_else(|| scaled.ascent());

        let glyph = gid.with_scale_and_position(scale, ab_glyph::point(0.0, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            let w = bounds.width().ceil().max(0.0) as usize;
            let h = bounds.height().ceil().max(0.0) as usize;
            let mut alpha = vec![0u8; w * h];
            outlined.draw(|x, y, c| {
                let idx = (y as usize) * w + (x as usize);
                if idx < alpha.len() {
                    alpha[idx] = (c.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            });
            CachedGlyph {
                width: w as u16,
                height: h as u16,
                bearing_x: bounds.min.x.floor() as i16,
                bearing_y: bounds.min.y.floor() as i16,
                advance,
                alpha,
            }
        } else {
            CachedGlyph {
                width: 0,
                height: 0,
                bearing_x: 0,
                bearing_y: 0,
                advance,
                alpha: Vec::new(),
            }
        }
    }

    pub fn measure(&mut self, text: &str, size_px: f32, face: FontFace) -> f32 {
        let mut w = 0.0;
        for ch in text.chars() {
            w += self.glyph(ch, size_px, face).advance;
        }
        w
    }

    pub fn wrap(&mut self, text: &str, max_w: f32, size_px: f32, face: FontFace) -> Vec<String> {
        let max_w = max_w.max(size_px * 2.0);
        let mut lines = Vec::new();
        for raw in text.split('\n') {
            if raw.is_empty() {
                lines.push(String::new());
                continue;
            }
            let mut cur = String::new();
            let mut cur_w = 0.0f32;
            let mut last_sp: Option<usize> = None;

            for ch in raw.chars() {
                let adv = self.glyph(ch, size_px, face).advance;
                if cur_w + adv > max_w && !cur.is_empty() {
                    if let Some(sp) = last_sp.take() {
                        let tail = cur[sp..].trim_start().to_owned();
                        cur.truncate(sp);
                        lines.push(cur.trim_end().to_owned());
                        cur = tail;
                        cur_w = self.measure(&cur, size_px, face);
                    } else {
                        lines.push(std::mem::take(&mut cur));
                        cur_w = 0.0;
                    }
                }
                if ch == ' ' {
                    last_sp = Some(cur.len());
                }
                cur.push(ch);
                cur_w += adv;
            }
            lines.push(cur);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }
}
