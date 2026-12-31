//! The window with every part of the context as it's sent: how much each takes in a strip, a list of them, and the text of the one that's chosen.
//!
//! The text is as it is, in letters of one width, so where its lines end follows from how wide each letter is, and only what's in sight is ever drawn.

use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use qingqi::area::word;
use qingqi::el::{self, Color, Cut, col, row, text};
use qingqi::font::Style;
use qingqi::keys::{Key, Mods};
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::window::Window;

use crate::app::{App, Dialog, Do, Shape};
use crate::bend::mark;
use crate::ctx::{Bit, Context, Of, Sort, weigh};
use crate::look::{Look, Tone, a};
use crate::paths::size;
use crate::pics::{Pics, Seen, Shot};
use crate::say::{SEP, count};
use crate::signs::Sign;
use crate::view::El;
use crate::words::{tr, tr_as};

/// The window: which part is shown, which of them are listed, what of a call is shown, and the text.
#[derive(Default)]
pub struct Raw { pub at: usize, pub filter: u8, pub list: Scroll, pub only: Option<Of>, pub page: Page }

// ---------- The strip ----------

/// Some parts that follow each other: from which to which, the largest of them, and how wide they are together.
#[derive(Clone, PartialEq, Debug)]
struct Bin { from: usize, to: usize, most: usize, w: f32 }
/// No less than this can be seen, and pressed.
const THIN: f32 = 3.0;
const GAP: f32 = 1.0;
/// How high all of what can be pointed at is.
const STRIP: f32 = 28.0;
/// How the parts share this much room. Those that would be too thin and are next to each other are one, but not the one that's shown.
fn bins(sizes: &[(u64, u8)], at: usize, all: u64, room: f32) -> Vec<Bin> {
    let by = room / all.max(1) as f32;
    let (mut v, mut thin): (Vec<Bin>, f32) = (vec![], THIN);
    loop {
        for (i, (n, g)) in sizes.iter().enumerate() {
            let w = *n as f32 * by;
            match v.last_mut().filter(|b| i != at && b.to != at && w < thin && b.w < thin && sizes[b.to].1 == *g) {
                Some(b) => { if *n > sizes[b.most].0 { b.most = i; } (b.to, b.w) = (i, b.w + w); }
                None => v.push(Bin { from: i, to: i, most: i, w }),
            }
        }
        // Of very many more go together, or all would be as thin as each other and say nothing.
        if v.len() as f32 * (THIN + GAP) * 1.6 <= room || thin > 24.0 { break; }
        v.clear();
        thin *= 1.5;
    }
    // What the thin ones get more is taken from the others.
    let room = (room - GAP * v.len().saturating_sub(1) as f32).max(0.0);
    let least = THIN.min(room / v.len().max(1) as f32);
    let own: Vec<f32> = v.iter().map(|b| b.w).collect();
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..24 { let by = (lo + hi) / 2.0; if own.iter().map(|w| (w * by).max(least)).sum::<f32>() > room { hi = by; } else { lo = by; } }
    for (b, w) in v.iter_mut().zip(own) { b.w = (w * lo).max(least); }
    v
}

// ---------- The text ----------

/// A picture that's shown with the text, and what's said about it.
struct Picture { shot: Option<Rc<Shot>>, about: String }
fn picture(p: &Path, pics: &Pics) -> Picture {
    let kind = |s: &Shot| { let mut b = [0; 12]; std::fs::File::open(&s.file).and_then(|mut f| std::io::Read::read(&mut f, &mut b)).ok(); match &b { [0x89, b'P', b'N', b'G', ..] => "PNG", [0xff, 0xd8, ..] => "JPEG", [b'G', b'I', b'F', ..] => "GIF", [b'R', b'I', b'F', b'F', .., b'W', b'E', b'B', b'P'] => "WebP", _ if s.any => "SVG", _ => "" } };
    let shot = pics.of(p);
    let about = match &shot { Some(s) => [kind(s).to_owned(), std::fs::metadata(p).map(|m| size(m.len())).unwrap_or_default(), format!("{}×{}", s.w, s.h)].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(SEP), None => tr("图片文件已经不在了").into() };
    Picture { shot, about }
}
/// Something in the text, from top to bottom.
enum What { Label(Of), Rule, /** Lines of the text. */ Rows(Range<usize>), /** Something that isn't in the text. */ Word(String), Picture(usize, (f32, f32)) }
struct Piece { y: f32, h: f32, what: What }

/// The text of one part.
#[derive(Default)]
pub struct Page {
    text: String, /** Where each of its texts is in that. */ parts: Vec<(Of, Range<usize>)>, pics: Vec<Picture>, /** It's only a picture. */ bare: bool,
    rows: Vec<(u32, u32)>, laid: Vec<Piece>, /** What they were laid out for: how wide, the size of the letters, and pixels per point. */ of: Option<(f32, f32, f32)>, wide: Wide,
    pub scroll: Scroll, rect: [f32; 4], line: f32, sel: (usize, usize), /** Text is being chosen, and the pointer is there. */ pulls: Option<(f32, f32)>,
}
/// How wide letters are, in pixels.
#[derive(Default)]
struct Wide { plain: Vec<f32>, other: HashMap<char, f32> }
impl Wide {
    fn of(&mut self, p: &mut Painter, st: Style, c: char) -> f32 {
        if self.plain.is_empty() { self.plain = (0..128u8).map(|b| if b < 32 || b == 127 { 0.0 } else { p.fonts.shape((b as char).encode_utf8(&mut [0; 4]), st, &mut vec![]) }).collect(); }
        match self.plain.get(c as usize) { Some(w) => *w, None => *self.other.entry(c).or_insert_with(|| if c.is_control() { 0.0 } else { p.fonts.shape(c.encode_utf8(&mut [0; 4]), st, &mut vec![]) }) }
    }
    /// The same for one that has been met before, `x` from where its line begins: a tab goes to the next fourth place.
    fn at(&self, c: char, x: f32) -> f32 { if c == '\t' { self.tab(x) } else { self.known(c) } }
    fn tab(&self, x: f32) -> f32 { let w = self.plain.get(32).map_or(1.0, |w| w * 4.0).max(1.0); ((x / w + 0.01).floor() + 1.0) * w - x }
    /// How far it is to the end of this, from where its line begins.
    fn across(&self, s: &str) -> f32 { s.chars().fold(0.0, |x, c| x + self.at(c, x)) }
    fn known(&self, c: char) -> f32 { self.plain.get(c as usize).copied().unwrap_or_else(|| self.other.get(&c).copied().unwrap_or(0.0)) }
}
fn closes(c: char) -> bool { matches!(c, '\u{ff0c}' | '\u{3001}' | '\u{3002}' | '\u{ff1b}' | '\u{ff1a}' | '\u{ff1f}' | '\u{ff01}' | '\u{ff09}' | '\u{300b}' | '\u{300d}' | '\u{300f}' | '\u{3011}' | '\u{201d}' | '\u{2019}' | '\u{2026}' | ',' | '.' | ';' | ':' | '?' | '!' | ')' | ']' | '}') }
fn opens(c: char) -> bool { matches!(c, '\u{ff08}' | '\u{300a}' | '\u{300c}' | '\u{300e}' | '\u{3010}' | '\u{201c}' | '\u{2018}') }
/// Where the lines of a text end that has so much room. `cell` is as wide as a plain letter can be. After a space or beside a letter that stands for itself if it can be, but not before what closes something.
fn rows(t: &str, from: usize, room: f32, cell: f32, wide: &mut dyn FnMut(char, f32) -> f32, out: &mut Vec<(u32, u32)>) {
    let mut at = from;
    for l in t.split('\n') {
        // Most lines are short, and that's seen at once.
        if l.len() as f32 * cell <= room && l.is_ascii() && !l.contains('\t') { out.push((at as u32, (at + l.len()) as u32)); at += l.len() + 1; continue; }
        let (mut begin, mut x, mut last, mut stop, mut before) = (0, 0.0, 0.0, 0, ' ');
        for (i, c) in l.char_indices() {
            let w = wide(c, x);
            let square = |c: char| c >= '\u{2e80}';
            if i > begin && !c.is_whitespace() && !closes(c) && (before.is_whitespace() || square(c) || square(before)) && !opens(before) { (stop, last) = (i, x); }
            if x + w > room && i > begin && !c.is_whitespace() {
                if stop > begin { out.push(((at + begin) as u32, (at + stop) as u32)); begin = stop; x -= last; } else { out.push(((at + begin) as u32, (at + i) as u32)); begin = i; x = 0.0; }
            }
            x += w;
            before = c;
        }
        out.push(((at + begin) as u32, (at + l.len()) as u32));
        at += l.len() + 1;
    }
}

const TOP: f32 = 14.0;
const PAD: f32 = 18.0;
impl Page {
    fn new(b: &Bit, only: Option<Of>, pics: &Pics) -> Page {
        let mut g = Page { bare: b.sort == Sort::Picture, ..Page::default() };
        for (of, t) in b.text.iter().filter(|t| only.is_none_or(|o| o == t.0)) {
            if !g.parts.is_empty() { g.text += "\n\n"; }
            let at = g.text.len();
            g.text += t;
            g.parts.push((*of, at..g.text.len()));
        }
        if only.is_none_or(|o| o == Of::Out) { g.pics = b.pics.iter().map(|p| picture(p, pics)).collect(); }
        g
    }
    /// Lays it out for this width, in points.
    fn lay(&mut self, p: &mut Painter, k: f32, w: f32, l: &Look) {
        let of = (w, l.t4, k);
        if self.of == Some(of) { return; }
        // The same text stays in sight.
        let seen = self.row_at(self.scroll.at + TOP).map(|r| self.rows[r].0);
        let st = style(l.t4, k);
        self.wide = Wide::default();
        (self.of, self.line) = (Some(of), (l.t4 * 1.55).round());
        (self.rows, self.laid) = (vec![], vec![]);
        let room = (w - PAD * 2.0).max(40.0) * k;
        let mut y = TOP;
        let mut put = |v: &mut Vec<Piece>, h: f32, what: What| { v.push(Piece { y, h, what }); y += h; };
        let show = |v: &mut Vec<Piece>, put: &mut dyn FnMut(&mut Vec<Piece>, f32, What), pics: &[Picture]| for (i, g) in pics.iter().enumerate() {
            if let Some(s) = &g.shot { let (a, b) = s.fit(room.min(480.0 * k), 300.0 * k); put(v, b / k + 4.0, What::Picture(i, (a / k, b / k))); }
            put(v, 26.0, What::Word(g.about.clone()));
        };
        let mut v = vec![];
        if self.bare { show(&mut v, &mut put, &self.pics); }
        let several = self.parts.len() > 1;
        for (i, (of, r)) in self.parts.iter().enumerate() {
            // Only what went wrong is set apart by a line. What the others are is said above them.
            if several { if i > 0 { if *of == Of::Bad { put(&mut v, 29.0, What::Rule); } else { put(&mut v, 14.0, What::Word(String::new())); } } put(&mut v, 26.0, What::Label(*of)); }
            if r.is_empty() { put(&mut v, 26.0, What::Word(if *of == Of::Out { tr("没有输出") } else { tr("没有内容") }.into())); }
            else {
                let from = self.rows.len();
                let wide = &mut self.wide;
                wide.of(p, st, ' ');
                let cell = wide.plain.iter().copied().fold(1.0, f32::max);
                rows(&self.text[r.clone()], r.start, room, cell, &mut |c, x| { let w = wide.of(p, st, c); if c == '\t' { wide.tab(x) } else { w } }, &mut self.rows);
                put(&mut v, (self.rows.len() - from) as f32 * self.line, What::Rows(from..self.rows.len()));
            }
            if *of == Of::Out && !self.bare && !self.pics.is_empty() { put(&mut v, 8.0, What::Word(String::new())); show(&mut v, &mut put, &self.pics); }
        }
        self.laid = v;
        self.scroll.fit(self.rect[3].max(1.0), y + 20.0);
        if let Some(b) = seen.filter(|b| *b > 0) && let Some(y) = self.y_of(b) { self.scroll.to(y - TOP); }
    }
    fn row_at(&self, y: f32) -> Option<usize> { self.laid.iter().find_map(|q| if let What::Rows(r) = &q.what { (y >= q.y && y < q.y + q.h).then(|| r.start + ((y - q.y) / self.line) as usize) } else { None }) }
    fn y_of(&self, b: u32) -> Option<f32> { let n = self.rows.partition_point(|r| r.0 <= b).checked_sub(1)?; self.laid.iter().find_map(|q| if let What::Rows(r) = &q.what && r.contains(&n) { Some(q.y + (n - r.start) as f32 * self.line) } else { None }) }
    /// Which of its texts is read now: the last one that has come up to the top, or the last of all at the end. None if all of it is in sight.
    fn reads(&self) -> Option<Of> {
        if self.scroll.most() < 1.0 { return None; }
        let y = self.scroll.at + if self.scroll.at >= self.scroll.most() - 1.0 { self.scroll.view } else { 60.0 };
        self.laid.iter().filter(|q| q.y <= y).filter_map(|q| if let What::Label(o) = q.what { Some(o) } else { None }).last()
    }
    /// The byte nearest to a point of the window.
    fn byte(&self, x: f32, y: f32) -> usize {
        let y = y - self.rect[1] + self.scroll.at;
        let mut n = None;
        for q in &self.laid { if let What::Rows(r) = &q.what { if y < q.y { n = n.or(Some(r.start)); break; } n = Some((r.start + ((y - q.y) / self.line) as usize).min(r.end - 1)); } }
        let Some((a, z)) = n.and_then(|n| self.rows.get(n)).map(|r| (r.0 as usize, r.1 as usize)) else { return 0 };
        let k = self.of.map_or(1.0, |o| o.2);
        let (to, mut at) = ((x - self.rect[0] - PAD) * k, 0.0);
        for (i, c) in self.text[a..z].char_indices() { let w = self.wide.at(c, at); if to < at + w / 2.0 { return a + i; } at += w; }
        z
    }
    fn has(&self, x: f32, y: f32) -> bool { let r = self.rect; x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] }
    pub fn chosen(&self) -> &str { let (a, b) = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1)); self.text.get(a..b).unwrap_or_default() }
    pub fn is_empty(&self) -> bool { self.parts.is_empty() && self.pics.is_empty() }
    pub fn all(&mut self) { self.sel = (0, self.text.len()); }
    fn down(&mut self, x: f32, y: f32, clicks: u32, extend: bool) {
        let b = self.byte(x, y);
        let t = &self.text;
        self.sel = match clicks { 1 => (if extend { self.sel.0 } else { b }, b), 2 => { let r = word(t, b); (r.start, r.end) } _ => (t[..b].rfind('\n').map_or(0, |i| i + 1), t[b..].find('\n').map_or(t.len(), |i| b + i)) };
        if clicks == 1 { self.pulls = Some((x, y)); }
    }
    pub fn drag(&mut self, x: f32, y: f32) { if self.pulls.is_some() { self.pulls = Some((x, y)); self.sel.1 = self.byte(x, y); } }
    pub fn up(&mut self) { self.pulls = None; }
    /// Draws it into its place, in points. How long until it has to be drawn again.
    fn paint(&mut self, p: &mut Painter, k: f32, r: [f32; 4], l: &Look, t: &Tone, pics: &Pics) -> Option<Duration> {
        self.rect = r;
        self.lay(p, k, r[2], l);
        let mut next = None;
        // It goes on by itself while text is chosen beyond an end.
        if let Some((x, y)) = self.pulls {
            let by = (y - r[1] - r[3]).max(0.0) + (y - r[1]).min(0.0);
            if by != 0.0 { let to = self.scroll.at + by.clamp(-60.0, 60.0) * 0.4; self.scroll.to(to); self.sel.1 = self.byte(x, y); next = Some(Duration::from_millis(16)); }
        }
        let total = self.laid.last().map_or(0.0, |q| q.y + q.h) + 20.0;
        self.scroll.fit(r[3], total);
        let st = style(l.t4, k);
        let px = |v: f32| (v * k).round();
        let clip = p.clip;
        p.clip = [clip[0].max(px(r[0])), clip[1].max(px(r[1])), clip[2].min(px(r[0] + r[2])), clip[3].min(px(r[1] + r[3]))];
        let first = p.quads.len();
        let (left, top) = (px(r[0] + PAD), r[1] - self.scroll.at);
        let sel = (self.sel.0.min(self.sel.1), self.sel.0.max(self.sel.1));
        let put = |p: &mut Painter, s: &str, mono: bool, y: f32, h: f32, c: Color| { let st = Style { mono, ..st }; let (up, tall) = p.fonts.line(st); let l = p.line(s, st); p.text(&l, st, left, px(y) + up + (px(h) - tall) / 2.0, c); };
        for q in self.laid.iter().filter(|q| q.y + q.h > self.scroll.at && q.y < self.scroll.at + r[3]) {
            let y = top + q.y;
            match &q.what {
                What::Label(o) => put(p, o.name(), false, y, 20.0, if *o == Of::Bad { t.bad } else { t.dim }),
                What::Word(s) => put(p, s, false, y, 22.0, t.dim),
                What::Rule => p.rect([left, px(y + 14.0), px(r[2] - PAD * 2.0), k.round().max(1.0)], 0.0, t.line),
                What::Picture(i, (w, h)) => if let Some(s) = &self.pics[*i].shot {
                    let to = [left, px(y), px(*w), px(*h)];
                    match pics.see(s, w * k, h * k, l.r6 * k) {
                        Seen::Here(i, f, clear) => { if f < 1.0 { next = Some(Duration::ZERO); } if clear.is_some() { p.rect(to, l.r6 * k, crate::flow::behind(clear, t)); } p.picture(&i, to, [255, 255, 255, (f * 255.0) as u8]); }
                        Seen::Waits(Some(i)) => p.picture(&i, to, [255; 4]),
                        _ => p.rect(to, l.r6 * k, t.soft),
                    }
                },
                What::Rows(rows) => {
                    let from = ((self.scroll.at - q.y) / self.line).max(0.0) as usize;
                    for n in rows.start + from..rows.end.min(rows.start + from + (r[3] / self.line) as usize + 3) {
                        let (a, z) = (self.rows[n].0 as usize, self.rows[n].1 as usize);
                        let y = y + (n - rows.start) as f32 * self.line;
                        let s = &self.text[a..z];
                        if sel.0 < sel.1 && sel.0 <= z && sel.1 > a {
                            let to = |b: usize| self.wide.across(&self.text[a..b.clamp(a, z)]);
                            // A line break that's chosen too shows as a little more.
                            let more = if sel.1 > z && self.text[z..].starts_with('\n') { 4.0 * k } else { 0.0 };
                            let (x, e) = (to(sel.0), to(sel.1) + more);
                            if e > x { p.rect([left + x, px(y), e - x, px(y + self.line) - px(y)], 0.0, t.select); }
                        }
                        let (mut x, mut b) = (left, 0);
                        for part in s.split('\t') {
                            if !part.is_empty() {
                                let plain: std::borrow::Cow<str> = if part.contains(char::is_control) { part.replace(char::is_control, "").into() } else { part.into() };
                                let (up, tall) = p.fonts.line(st);
                                let l = p.line(&plain, st);
                                p.text(&l, st, x, px(y) + up + (px(y + self.line) - px(y) - tall) / 2.0, t.ink);
                            }
                            b += part.len() + 1;
                            x = left + self.wide.across(&s[..b.min(s.len())]);
                        }
                    }
                }
            }
        }
        p.clip = clip;
        crate::menu::fade(&mut p.quads[first..], r.map(|v| v * k), (self.scroll.at > 0.5, self.scroll.at < self.scroll.most() - 0.5), k);
        next
    }
}
fn style(size: f32, k: f32) -> Style { Style { size: (size * k * 64.0) as i32, bold: false, mono: true } }

// ---------- The window ----------

/// How high a part is in the list, and what's above those of one kind, the first time and after others.
const ITEM: f32 = 32.0;
const HEAD: [f32; 2] = [28.0, 40.0];
/// What's in the list, and where: a part, or what's above some of them.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Entry { item: Option<usize>, group: u8, y: f32, h: f32 }
fn entries(c: &Context, filter: u8) -> Vec<Entry> {
    let (mut v, mut y, mut last) = (Vec::<Entry>::with_capacity(c.bits.len() + 3), 0.0, 0);
    let mut put = |item, group, h| { v.push(Entry { item, group, y, h }); y += h; };
    for (i, b) in c.bits.iter().enumerate().filter(|(_, b)| filter == 0 || b.group() == filter) {
        let g = b.group();
        if g != last { put(None, g, HEAD[(last != 0) as usize]); last = g; }
        put(Some(i), g, ITEM);
    }
    v
}
fn group(g: u8) -> &'static str { match g { 0 => tr("全部"), 1 => tr("系统"), 2 => tr("工具"), _ => tr_as("消息", "group") } }
/// Between things in the window.
const EDGE: f32 = 20.0;

impl App {
    /// The one that's shown.
    fn raw_bit(&self) -> Option<&Bit> { self.ctx.as_ref()?.bits.get(self.raw.at) }
    /// Those that are listed.
    fn raw_order(&self) -> Vec<usize> { self.ctx.as_ref().map_or(vec![], |c| entries(c, self.raw.filter).iter().filter_map(|e| e.item).collect()) }
    /// Those that the pointer is on, in the list or in the strip.
    fn raw_hot(&self) -> Option<Range<usize>> {
        if let Some(i) = self.hot.strip_prefix("ri-") { let i = i.parse().ok()?; return Some(i..i + 1); }
        let (a, b) = self.hot.strip_prefix("rt-")?.split_once('-')?;
        Some(a.parse().ok()?..b.parse::<usize>().ok()? + 1)
    }
    fn strip(&self, c: &Context, room: f32) -> El {
        let (t, dark) = (&self.tone, self.is_dark());
        let hot = self.raw_hot();
        let lack = c.lack.as_ref().map(|l| l.1).filter(|n| *n > 0);
        // What isn't told is the first, and can't be pressed.
        let n = lack.is_some() as usize;
        let sizes: Vec<(u64, u8)> = lack.into_iter().map(|l| (l, 0)).chain(c.bits.iter().map(|b| (b.tokens, b.group()))).collect();
        let v = bins(&sizes, self.raw.at + n, c.all, room);
        // What the pointer is on is said by one mark that goes along, and all else stays as it is.
        let lit = if self.hot == "rt-lack" { Some("rm-0".to_owned()) } else { hot.and_then(|h| v.iter().find(|b| b.from >= n && h.start <= b.to - n && h.end > b.from - n)).map(|b| format!("rm-{}", b.from)) };
        let last = v.len().saturating_sub(1);
        row().w(room).h(STRIP).child(mark("raw-strip", lit.as_deref(), 3.0, a(t.ink, 0.5))).children(v.into_iter().enumerate().map(|(at, b)| {
            // The room between two of them is theirs, so that there's always one the pointer is on.
            let (l, r) = (if at > 0 { GAP / 2.0 } else { 0.0 }, if at < last { GAP / 2.0 } else { 0.0 });
            let of = |e: El| row().w(l + b.w + r).h(STRIP).pl(l).center_y().child(el::el().key(format!("rm-{}", b.from)).pin(Some(l - 2.0), Some((STRIP - 16.0) / 2.0), None, None).size(b.w + 4.0, 16.0)).child(e);
            if b.from < n { return of(el::el().w(b.w).h(8.0).radius(2.0).fill(Sort::Rest.colour(dark))).key("rt-lack").on_press(Do::Nothing).hint(tr!("{}：没有列出，约 {}", c.lack.as_ref().map_or("", |l| &l.0), count(sizes[0].0))); }
            let (from, to, most) = (b.from - n, b.to - n, b.most - n);
            let q = &c.bits[most];
            let on = (from..=to).contains(&self.raw.at);
            let ink = q.sort.colour(dark);
            let (h, ink) = if on { (18.0, if b.w < 8.0 { t.ink } else { ink }) } else { (8.0, a(ink, 0.8)) };
            let more = to - from;
            let tokens = c.bits[from..=to].iter().map(|b| b.tokens).sum();
            // What it is goes first, as that's what the colour stands for.
            let name = short(q.called());
            let name = name.trim_end_matches(['。', '，', '；', '：', '.', ',', ';', ':']);
            let name = if q.called() != q.sort.name() { tr!("{}：{}", q.sort.name(), name) } else { name.to_owned() };
            let hint = if more > 0 { tr!("{} 等 {} 部分，约 {}", name, more + 1, count(tokens)) } else { tr!("{}，约 {}", name, count(tokens)) };
            let bar = el::el().w(b.w).h(h).radius((b.w / 2.0).min(if on { 4.0 } else { 2.0 })).fill(ink);
            of(if on && b.w >= 8.0 { bar.ring(t.ink, 2.0) } else { bar }).key(format!("rt-{from}-{to}")).label(q.called()).on_press(Do::RawAt(most)).hint(hint)
        }))
    }
    /// Every part as it's sent, in a window over the rest.
    pub fn raw(&self, s: &Shape) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (w, h) = (1160f32.min(s.w - 32.0), 860f32.min(s.h - 32.0));
        let title = row().w_full().h(54.0).pl(EDGE).pr(12.0).center_y().child(text(tr("明细"), l.t2, t.ink).bold().cut(Cut::End).grow(1.0)).child(self.button(Sign::Close, l.h32, l.r6, 14.0, "no", tr("关闭（Esc）"), Do::No));
        let e = col().key("dialog").w(w).h(h).radius(l.r16).fill(crate::look::over(t.menu, t.view)).border(t.edge).shadow(t.lift(40.0)).on_press(Do::Nothing).child(title);
        let Some(c) = &self.ctx else { return self.shaded(e) };
        let has = |n: u8| n == 0 || c.bits.iter().any(|b| b.group() == n);
        let way = |n: u8| row().key(format!("rf-{n}")).label(group(n)).h(l.h32 - 4.0).px(10.0).center_y().radius((l.r10 - 2.0).max(0.0)).on_press(Do::RawOnly(n)).child(self.small(group(n), if self.raw.filter == n { t.ink } else { t.dim }));
        let ways = row().padding(2.0).radius(l.r10).fill(t.soft).child(mark("raw-way", Some(&format!("rf-{}", self.raw.filter)), (l.r10 - 2.0).max(0.0), t.pick)).children((0..4).filter(|n| has(*n)).map(way));
        let room = w - EDGE * 2.0;
        let line = || row().w_full().px(EDGE);
        let mut e = e.child(line().h(32.0).center_y().child(ways).child(el::el().grow(1.0)).child(self.small(tr!("{} 部分{}{} token", c.bits.len(), SEP, count(c.all)), t.dim)));
        let mut left = h - 54.0 - 32.0 - 40.0;
        if let Some((what, n)) = &c.lack { e = e.child(line().pt(8.0).h(28.0).child(self.small(if *n > 0 { tr!("这个版本的 LiteMiyu 没有列出{}，约 {} token", what, count(*n)) } else { tr!("这个版本的 LiteMiyu 没有列出{}", what) }, t.dim))); left -= 28.0; }
        e = e.child(line().h(40.0).center_y().child(self.strip(c, room)));
        // Where there's no room for the list, the strip and the arrows lead from one to the next.
        let side = if w < 560.0 { 0.0 } else if w < 860.0 { 220.0 } else { 276.0 };
        let high = left - EDGE;
        let mut body = line().h(high).gap(if side > 0.0 { 14.0 } else { 0.0 });
        if side > 0.0 { body = body.child(self.raw_list(c, side, high)); }
        self.shaded(e.child(body.child(self.reader(room - side - if side > 0.0 { 14.0 } else { 0.0 }, high))))
    }
    fn raw_list(&self, c: &Context, w: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (v, at, hot) = (entries(c, self.raw.filter), self.raw.list.at, self.raw_hot());
        let from = v.partition_point(|e| e.y + e.h <= at);
        let to = v.partition_point(|e| e.y < at + h);
        let end = v.last().map_or(0.0, |e| e.y + e.h);
        // Only those in sight are there.
        col().w(w).h(h).key("raw-list").scroll(at).child(el::el().w_full().h(v.get(from).map_or(0.0, |e| e.y))).children(v[from..to].iter().map(|e| {
            let Some(i) = e.item else {
                let (n, all) = c.bits.iter().filter(|b| b.group() == e.group).fold((0, 0), |a, b| (a.0 + 1, a.1 + b.tokens));
                return col().w_full().h(e.h).child(el::el().grow(1.0)).child(row().w_full().h(28.0).pl(10.0).pr(14.0).gap(8.0).center_y().child(self.small(group(e.group), t.dim)).child(self.small(n.to_string(), t.dim).grow(1.0)).child(self.small(count(all), t.dim)));
            };
            let b = &c.bits[i];
            let on = i == self.raw.at;
            let lit = !on && hot.as_ref().is_some_and(|h| h.contains(&i));
            row().key(format!("ri-{i}")).label(b.called()).w_full().h(e.h).pl(10.0).pr(14.0).gap(10.0).radius(l.r6 + 2.0).center_y().fill(if on { t.pick } else if lit && !self.hot.starts_with("ri-") { t.over } else { [0; 4] }).hover(if on { [0; 4] } else { t.over }).on_press(Do::RawAt(i))
                .child(self.sign(b.sort.sign(), 14.0, b.sort.colour(self.is_dark())))
                .child(text(b.called(), l.t3, t.ink).cut(if b.sort == Sort::View { Cut::Path } else { Cut::End }).grow(1.0)).child(self.small(count(b.tokens), t.dim))
        })).child(el::el().w_full().h(end - v.get(to).map_or(end, |e| e.y)))
    }
    fn reader(&self, w: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = col().w(w).h(h).radius(l.r12).fill(a(t.ink, 0.03)).border(t.line);
        let Some(b) = self.raw_bit() else { return e.center().child(self.small(tr("没有内容"), t.dim)) };
        let v = self.raw_order();
        let n = v.iter().position(|i| *i == self.raw.at);
        let step = |s: Sign, key: &str, hint: &str, to: Option<&usize>| match to { Some(i) => self.button(s, l.h32, l.r6, 15.0, key, hint, Do::RawAt(*i)), None => row().size(l.h32, l.h32).center().child(self.sign(s, 15.0, a(t.ink, 0.25))) };
        let chars: usize = b.text.iter().map(|t| t.1.chars().count()).sum();
        let about = tr!("{} 个字符，前面有 {} token", chars, b.before);
        let place = [b.at.clone(), tr!("约 {} token", count(b.tokens))].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(SEP);
        let copy = match self.raw.only { None => tr("复制"), Some(Of::In) => tr("复制输入"), Some(Of::Bad) => tr("复制错误"), Some(_) => tr("复制输出") };
        let title = if matches!(b.sort, Sort::User | Sort::Say | Sort::Think) { b.sort.name() } else { b.called() };
        let head = row().w_full().h(58.0).pl(PAD).pr(10.0).gap(2.0).center_y()
            .child(col().key("raw-about").on_press(Do::Nothing).hint(about).grow(1.0).gap(2.0).child(row().w_full().gap(8.0).center_y().child(self.sign(b.sort.sign(), 15.0, b.sort.colour(self.is_dark()))).child(text(title, l.t3, t.ink).cut(if b.sort == Sort::View { Cut::Path } else { Cut::End }).grow(1.0))).child(self.small(place, t.dim)))
            .child(el::el().w(8.0))
            .child(step(Sign::Left, "raw-back", tr("上一项（↑）"), n.and_then(|n| v.get(n.checked_sub(1)?)))).child(step(Sign::Right, "raw-next", tr("下一项（↓）"), n.and_then(|n| v.get(n + 1))))
            .child(self.button(Sign::Copy, l.h32, l.r6, 14.0, "raw-copy", copy, Do::RawCopy));
        let mut e = e.child(head).child(el::el().w_full().h(1.0).fill(t.line));
        if b.is_call() {
            let reads = if self.raw.only.is_none() { self.raw.page.reads() } else { None };
            let all: f64 = b.text.iter().map(|t| weigh(&t.1)).sum::<f64>().max(1.0);
            let tab = |of: Option<Of>, s: &str, n: Option<u64>| {
                let on = self.raw.only == of;
                let ink = if on || of.is_some() && of == reads { if of == Some(Of::Bad) { t.bad } else { t.ink } } else { t.dim };
                row().key(format!("rs-{of:?}")).label(s).h(26.0).px(9.0).gap(6.0).radius(l.r6).center_y().fill(if on { t.pick } else { [0; 4] }).hover(if on { [0; 4] } else { t.over }).on_press(Do::RawPart(of)).child(self.small(s, ink)).children(n.map(|n| self.small(count(n), t.dim)))
            };
            e = e.child(row().w_full().h(38.0).px(PAD - 9.0).gap(2.0).center_y().child(tab(None, tr("全部"), None)).children(b.text.iter().map(|(of, s)| tab(Some(*of), of.name(), Some((weigh(s) / all * b.tokens as f64).round() as u64))))).child(el::el().w_full().h(1.0).fill(t.line));
        }
        e.child(el::el().key("raw-text").on_press(Do::Nothing).w_full().grow(1.0))
    }

    // ---------- What's done in it ----------

    /// Opens it at this part.
    pub fn raw_open(&mut self, i: usize) { self.raw = Raw::default(); self.dialog = Some(Dialog::Raw); self.raw_to(i); }
    /// Opens it at the largest part of this sort.
    pub fn raw_sort(&mut self, s: Sort) { if let Some(i) = self.ctx.as_ref().and_then(|c| c.bits.iter().enumerate().filter(|b| b.1.sort == s).max_by_key(|b| (b.1.tokens, std::cmp::Reverse(b.0))).map(|b| b.0)) { self.raw_open(i); } }
    /// Shows this part, and where it is in the list.
    pub fn raw_to(&mut self, i: usize) {
        let Some(c) = &self.ctx else { return };
        let Some(b) = c.bits.get(i) else { return };
        if self.raw.filter != 0 && self.raw.filter != b.group() { self.raw.filter = 0; }
        (self.raw.at, self.raw.only, self.raw.page) = (i, None, Page::new(b, None, &self.pics));
        let v = entries(c, self.raw.filter);
        let Some(e) = v.iter().find(|e| e.item == Some(i)) else { return };
        // As high as it's going to be, if it hasn't been drawn yet.
        let view = self.rect("raw-list").map_or(self.size().1.min(892.0) - 32.0 - 146.0, |r| r[3]);
        self.raw.list.fit(view, v.last().map_or(0.0, |e| e.y + e.h));
        self.raw.list.show(e.y, e.h, 44.0);
    }
    pub fn raw_only(&mut self, f: u8) { self.raw.filter = f; self.raw.list.to(0.0); let v = self.raw_order(); if let Some(i) = if v.contains(&self.raw.at) { Some(self.raw.at) } else { v.first().copied() } { let (at, only) = (self.raw.at, self.raw.only); if i != at { self.raw_to(i); } else { let page = std::mem::take(&mut self.raw.page); self.raw_to(i); (self.raw.only, self.raw.page) = (only, page); } } }
    pub fn raw_part(&mut self, of: Option<Of>) { if self.raw.only != of && let Some(b) = self.ctx.as_ref().and_then(|c| c.bits.get(self.raw.at)) { (self.raw.only, self.raw.page) = (of, Page::new(b, of, &self.pics)); } }
    pub fn raw_copy(&mut self, w: &mut Window) {
        let Some(t) = self.raw_bit().map(|b| b.text.iter().filter(|t| self.raw.only.is_none_or(|o| o == t.0) && !t.1.is_empty()).map(|t| &t.1[..]).collect::<Vec<_>>().join("\n\n")) else { return };
        w.copy_text(&t);
        self.tell(tr!("已复制 {} 个字符", t.chars().count()));
    }
    pub fn raw_key(&mut self, k: Key, m: Mods, w: &mut Window) {
        let v = self.raw_order();
        let at = v.iter().position(|i| *i == self.raw.at).unwrap_or(0);
        let to = match k {
            Key::Escape => { self.dialog = None; return; }
            Key::Command('c') => { let t = self.raw.page.chosen(); if !t.is_empty() { w.copy_text(t); } return; }
            Key::Command('a') => return self.raw.page.all(),
            Key::PageUp | Key::PageDown => return crate::flow::roll(&mut self.raw.page.scroll, if k == Key::PageUp { -1.0 } else { 1.0 }),
            Key::Left | Key::Right | Key::Tab => {
                let Some(b) = self.raw_bit().filter(|b| b.is_call()) else { return };
                let all: Vec<Option<Of>> = std::iter::once(None).chain(b.text.iter().map(|t| Some(t.0))).collect();
                let (i, n) = (all.iter().position(|o| *o == self.raw.only).unwrap_or(0), all.len());
                let to = match k { Key::Left => i.saturating_sub(1), Key::Right => (i + 1).min(n - 1), _ if m.shift => (i + n - 1) % n, _ => (i + 1) % n };
                return self.raw_part(all[to]);
            }
            Key::Up => at.saturating_sub(1), Key::Down => at + 1, Key::Home => 0, Key::End => usize::MAX,
            _ => return,
        };
        if let Some(i) = v.get(to.min(v.len().saturating_sub(1))).filter(|i| **i != self.raw.at) { self.raw_to(*i); }
    }
    /// The pointer is on the text.
    pub fn on_raw(&self, x: f32, y: f32) -> bool { matches!(self.dialog, Some(Dialog::Raw)) && self.raw.page.has(x, y) && self.rect("raw-text").is_some() }
    pub fn raw_down(&mut self, x: f32, y: f32, clicks: u32, extend: bool) { self.raw.page.down(x, y, clicks, extend); }
    pub fn raw_wheel(&mut self, x: f32, dy: f32, wheel: bool, end: bool) { if self.rect("raw-list").is_some_and(|r| x < r[0] + r[2]) { &mut self.raw.list } else { &mut self.raw.page.scroll }.wheel(dy, wheel, end); }
    /// Lays the text out before the window around it is made, which says something of it.
    pub fn raw_ready(&mut self, p: &mut Painter) { if self.raw.page.of.is_none() && matches!(self.dialog, Some(Dialog::Raw)) && let Some(r) = self.rect("raw-text") { self.raw.page.rect = r; self.raw.page.lay(p, self.k, r[2], &self.look); } }
    /// Draws what isn't made of boxes, once its place is known. `top` is where the window began. Whether something moves on, and how long until it's drawn again.
    pub fn raw_draw(&mut self, p: &mut Painter, top: usize) -> (bool, Option<Duration>) {
        if !matches!(self.dialog, Some(Dialog::Raw)) { return (false, None); }
        let k = self.k;
        let mut glides = false;
        if let Some(r) = self.rect("raw-list") {
            let all = self.ctx.as_ref().and_then(|c| entries(c, self.raw.filter).last().map(|e| e.y + e.h)).unwrap_or(0.0);
            let l = &mut self.raw.list;
            l.fit(r[3], all);
            glides |= l.glide();
            crate::menu::fade(&mut p.quads[top..], r.map(|v| v * k), (l.at > 0.5, l.at < l.most() - 0.5), k);
        }
        let Some(r) = self.rect("raw-text") else { return (glides, None) };
        glides |= self.raw.page.scroll.glide();
        let read = self.raw.page.reads();
        let next = self.raw.page.paint(p, k, r, &self.look, &self.tone, &self.pics);
        // What's read is told above it, and that was drawn before.
        if self.raw.page.reads() != read { return (glides, Some(Duration::ZERO)); }
        (glides, next)
    }
}
/// The beginning of a name.
fn short(s: &str) -> String { if s.chars().count() > 48 { s.chars().take(47).chain(['…']).collect() } else { s.into() } }

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    fn context(v: &Value, used: u64) -> Context { Context::of("a", Some(v), &[], used, Path::new("/x"), None::<std::fs::File>) }

    #[test]
    fn the_strip_has_room_for_all_and_the_one_that_is_shown() {
        let sizes: Vec<(u64, u8)> = (0..600).map(|i| (if i % 50 == 7 { 4000 } else { 5 + i % 9 }, if i < 3 { 1 } else if i < 6 { 2 } else { 3 })).collect();
        let all = sizes.iter().map(|s| s.0).sum();
        for at in [0, 5, 57, 300, 599] {
            let v = bins(&sizes, at, all, 900.0);
            // None is left out, each is in one only, and it's never of two groups.
            assert_eq!((v[0].from, v.last().unwrap().to), (0, 599));
            assert!(v.windows(2).all(|w| w[0].to + 1 == w[1].from) && v.iter().all(|b| sizes[b.from].1 == sizes[b.to].1 && (b.from..=b.to).contains(&b.most)));
            assert!(v.iter().any(|b| b.from == at && b.to == at) && v.iter().all(|b| b.w >= THIN - 0.01));
            let wide = v.iter().map(|b| b.w).sum::<f32>() + GAP * (v.len() - 1) as f32;
            assert!((899.0..=900.1).contains(&wide), "{wide}");
        }
        // Where even that doesn't fit all are as thin as they have to be.
        let v = bins(&(0..200).map(|i| (1, i as u8)).collect::<Vec<_>>(), 0, 200, 300.0);
        assert!(v.iter().map(|b| b.w).sum::<f32>() + 199.0 <= 300.1);
        assert!(bins(&[], 0, 1, 300.0).is_empty());
    }
    #[test]
    fn lines_end_where_there_is_no_more_room() {
        let of = |t: &str, room: f32| { let mut v = vec![]; rows(t, 10, room, 1.0, &mut |c, _| if c as u32 >= 0x2e80 { 2.0 } else { 1.0 }, &mut v); v.into_iter().map(|(a, z)| t[a as usize - 10..z as usize - 10].to_owned()).collect::<Vec<_>>() };
        assert_eq!(of("one two three\n\nfour", 8.0), ["one two ", "three", "", "four"]);
        assert_eq!(of("abcdefghijkl", 5.0), ["abcde", "fghij", "kl"]);
        // What closes something isn't the first of a line.
        assert_eq!(of("一二三四，五六", 8.0), ["一二三", "四，五六"]);
        assert_eq!(of("", 5.0), [""]);
        assert_eq!(of("x", 0.0), ["x"]);
    }
    #[test]
    fn text_is_chosen_over_several_parts() {
        let mut p = Painter::new("sans-serif");
        let b = Bit { sort: Sort::Run, name: "x".into(), at: String::new(), text: vec![(Of::In, "ls\t-l".into()), (Of::Out, "一\n二".into())], pics: vec![], tokens: 1, before: 0 };
        let mut g = Page::new(&b, None, &Pics::new(None));
        g.rect = [100.0, 50.0, 400.0, 300.0];
        g.lay(&mut p, 1.0, 400.0, &crate::look::look(Default::default(), 1.0));
        assert_eq!((g.rows.len(), &g.text[..]), (3, "ls\t-l\n\n一\n二"));
        // From before the first letter to beyond the last one.
        g.down(0.0, 0.0, 1, false); g.drag(900.0, 900.0); g.up();
        assert_eq!(g.chosen(), g.text);
        let y = 50.0 + g.y_of(0).unwrap() + 2.0;
        g.down(121.0, y, 2, false);
        assert_eq!(g.chosen(), "ls");
        g.down(130.0, y, 3, false);
        assert_eq!(g.chosen(), "ls\t-l");
        // Only what's asked for is there.
        let g = Page::new(&b, Some(Of::Out), &Pics::new(None));
        assert_eq!(g.text, "一\n二");
    }
    #[test]
    fn a_long_list_is_in_groups() {
        let c = context(&json!({"request": {"messages": [{"role": "system", "content": "你是"}, {"role": "user", "content": "一"}, {"role": "assistant", "content": "二"}], "tools": [{"name": "a", "description": "x"}, {"name": "b", "description": "y"}]}}), 0);
        let of = |f| entries(&c, f).iter().map(|e| (e.item, e.group, e.y)).collect::<Vec<_>>();
        assert_eq!(of(0), [(None, 1, 0.0), (Some(0), 1, 28.0), (None, 2, 60.0), (Some(1), 2, 100.0), (Some(2), 2, 132.0), (None, 3, 164.0), (Some(3), 3, 204.0), (Some(4), 3, 236.0)]);
        assert_eq!(of(2), [(None, 2, 0.0), (Some(1), 2, 28.0), (Some(2), 2, 60.0)]);
    }
    #[test]
    #[ignore = "how long it takes with a request in a file: CTX_IN"]
    fn speed() {
        let v: Value = serde_json::from_slice(&std::fs::read(std::env::var("CTX_IN").unwrap()).unwrap()).unwrap();
        let at = std::time::Instant::now();
        let c = context(&v, 100_000);
        eprintln!("{} parts taken apart in {:?}", c.bits.len(), at.elapsed());
        if let Ok(p) = std::env::var("LOG_IN") { let at = std::time::Instant::now(); let c = Context::of("a", None, &[], 0, Path::new("/x"), std::fs::File::open(p).ok()); eprintln!("{} parts read from a log in {:?}", c.bits.len(), at.elapsed()); }
        let at = std::time::Instant::now();
        let n = entries(&c, 0).len() + bins(&c.bits.iter().map(|b| (b.tokens, b.group())).collect::<Vec<_>>(), 9, c.all, 1120.0).len();
        eprintln!("the list and the strip, {n} in all, in {:?}", at.elapsed());
        let b = c.bits.iter().max_by_key(|b| b.text.iter().map(|t| t.1.len()).sum::<usize>()).unwrap();
        let mut long = b.clone();
        long.text[0].1 = c.bits.iter().flat_map(|b| &b.text).map(|t| &t.1[..]).collect::<Vec<_>>().join("\n");
        let mut p = Painter::new("sans-serif");
        for b in [b, &long] {
            let at = std::time::Instant::now();
            let mut g = Page::new(b, None, &Pics::new(None));
            g.rect = [0.0, 0.0, 800.0, 600.0];
            g.lay(&mut p, 1.0, 800.0, &crate::look::look(Default::default(), 1.0));
            eprintln!("{} bytes in {} lines laid out in {:?}", g.text.len(), g.rows.len(), at.elapsed());
        }
    }
}
