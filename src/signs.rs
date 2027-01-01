//! The signs on buttons, in menus and along the line of time: lines on an area of 24 by 24, written as SVG does.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use qingqi::font::Style;
use qingqi::paint::{Quad, Kind, Painter, Pixels};
use qingqi::widgets::{path, symbol};

macro_rules! signs { ($($name:ident = $d:literal,)*) => {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum Sign { $($name),* }
    impl Sign { fn lines(self) -> &'static str { match self { $(Sign::$name => $d),* } } }
    #[cfg(test)] const ALL: &[Sign] = &[$(Sign::$name),*];
} }
signs! {
    Gear = "M8.15 5.32C8.83 4.93 9.29 4.31 9.50 3.48C9.71 2.66 10.35 2.24 11.42 2.24L12.58 2.24C13.65 2.24 14.29 2.66 14.50 3.48C14.71 4.31 15.17 4.93 15.85 5.32C16.54 5.72 17.30 5.81 18.12 5.58C18.95 5.35 19.63 5.69 20.16 6.62L20.74 7.62C21.28 8.55 21.24 9.31 20.63 9.91C20.01 10.51 19.71 11.20 19.71 12.00C19.71 12.80 20.01 13.49 20.63 14.09C21.24 14.69 21.28 15.45 20.74 16.38L20.16 17.38C19.63 18.31 18.95 18.65 18.12 18.42C17.30 18.19 16.54 18.28 15.85 18.68C15.17 19.07 14.71 19.69 14.50 20.52C14.29 21.34 13.65 21.76 12.58 21.76L11.42 21.76C10.35 21.76 9.71 21.34 9.50 20.52C9.29 19.69 8.83 19.07 8.15 18.68C7.46 18.28 6.70 18.19 5.88 18.42C5.05 18.65 4.37 18.31 3.84 17.38L3.26 16.38C2.72 15.45 2.76 14.69 3.37 14.09C3.99 13.49 4.29 12.80 4.29 12.00C4.29 11.20 3.99 10.51 3.37 9.91C2.76 9.31 2.72 8.55 3.26 7.62L3.84 6.62C4.37 5.69 5.05 5.35 5.88 5.58C6.70 5.81 7.46 5.72 8.15 5.32zM12 8.8a3.2 3.2 0 1 0 0 6.4a3.2 3.2 0 0 0 0-6.4z",
    Term = "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM7 9.500l3 2.500-3 2.500M12.500 15h4",
    Chip = "M5 4h14a1.500 1.500 0 0 1 1.500 1.500v4a1.500 1.500 0 0 1-1.500 1.500H5a1.500 1.500 0 0 1-1.500-1.500v-4A1.500 1.500 0 0 1 5 4zM5 13h14a1.500 1.500 0 0 1 1.500 1.500v4a1.500 1.500 0 0 1-1.500 1.500H5a1.500 1.500 0 0 1-1.500-1.500v-4A1.500 1.500 0 0 1 5 13zM7.500 7.500h.01M7.500 16.500h.01",
    Clip = "M20 11.5l-8.200 8.200a5 5 0 0 1-7.100-7.100L13 4.300a3.400 3.400 0 0 1 4.800 4.800l-8.300 8.300a1.700 1.700 0 0 1-2.400-2.400L14.700 7.500",
    Diff = "M12 4v9M7.500 8.500h9M7.500 19h9",
    Then = "M6 5v6a4 4 0 0 0 4 4h9M15 11l4 4-4 4", Left = "M15 5l-7 7l7 7",
    Aside = "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM15 5v14",
    Out = "M14 4h6v6M20 4l-9 9M18 14v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h4",
    Web = "M12 4a8 8 0 1 0 0 16a8 8 0 0 0 0-16zM4 12h16M12 4c2.500 2.200 3.800 5 3.800 8s-1.300 5.800-3.800 8c-2.500-2.200-3.800-5-3.800-8s1.300-5.800 3.800-8z",
    Branch = "M7 9v6M7 4a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5zM7 15a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5zM17 4a2.5 2.5 0 1 0 0 5a2.5 2.5 0 0 0 0-5zM17 9c0 4.5-6 2.5-9.500 6.200",
    More = "M12 5h.01M12 12h.01M12 19h.01", Side = "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM9 4v16",
    Plus = "M12 5v14M5 12h14", Minus = "M5 12h14", Close = "M6 6l12 12M18 6L6 18", Tick = "M5 12.5l5 5L20 7", Down = "M6 9l6 6 6-6", Up = "M6 15l6-6 6 6", Right = "M9 6l6 6-6 6", Below = "M6 9l6 6 6-6",
    Send = "M12 19V5M6 11l6-6 6 6", End = "M12 5v14M6 13l6 6 6-6",
    Copy = "M10 8h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2zM4 16a2 2 0 0 1-1-1.7V5a2 2 0 0 1 2-2h9.3A2 2 0 0 1 16 4",
    Find = "M11 4a7 7 0 1 0 0 14a7 7 0 0 0 0-14zM16 16l4.500 4.500",
    Undo = "M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3", Again = "M20 11a8 8 0 1 0-2.300 6.300M20 4v7h-7", Clock = "M12 4a8 8 0 1 0 0 16a8 8 0 0 0 0-16zM12 8v4l3 2",
    Dir = "M4 5h5l2 3h9a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a1 1 0 0 1 1-1z", Dirs = "M3 18.500V6a1 1 0 0 1 1-1h4.500l2 3H18a1 1 0 0 1 1 1v2M3 18.500l2.600-6.800a1 1 0 0 1 .95-.7H20.500a.8.8 0 0 1 .75 1.080L19.100 18.300a1.100 1.100 0 0 1-1.030.7H3.600a.6.6 0 0 1-.6-.5z", Bad = "M12 4l9 16H3zM12 10v4M12 17h.01", Set = "M4 7h9M18 7h2M4 17h2M11 17h9M15.500 5a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM8.500 15a2 2 0 1 0 0 4a2 2 0 0 0 0-4z", Bin = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13", Pen = "M4 20l1-5L16 4l4 4L9 19z",
    File = "M6 3h8l5 5v13H6zM14 3v5h5", Pic = "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15 9h.01",
    Info = "M12 4a8 8 0 1 0 0 16a8 8 0 0 0 0-16zM12 11v5M12 8h.01", Bulb = "M9 18h6M10 21h4M12 3a6 6 0 0 0-3.500 10.900V15h7v-1.100A6 6 0 0 0 12 3z", Star = "M4 5h16v11h-8l-4 4v-4H4zM12 8v3M12 13.500h.01", No = "M8.500 3h7L21 8.500v7L15.500 21h-7L3 15.500v-7zM12 8v5M12 16h.01", Code = "M8 7l-5 5 5 5M16 7l5 5-5 5",
    Shell = "M5 5h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2zM7 9.500l3 2.500-3 2.500M12.500 14.500h4", Eye = "M2.500 12c2.500-4.300 5.700-6.500 9.500-6.500s7 2.200 9.500 6.500c-2.500 4.300-5.700 6.500-9.500 6.500s-7-2.200-9.500-6.500zM12 9.300a2.700 2.700 0 1 0 0 5.400a2.700 2.700 0 0 0 0-5.400z", Stack = "M12 4l9 4.500-9 4.500-9-4.500zM3 13.500l9 4.500 9-4.500",
    Sync = "M8 20V5M4 9l4-4 4 4M16 4v15M12 15l4 4 4-4", Tag = "M4 4h7l9 9-7 7-9-9zM8 8h.01", Spark = "M10 4l1.900 5.100L17 11l-5.100 1.900L10 18l-1.900-5.100L3 11l5.100-1.900zM18.500 15v5M16 17.500h5",
    Stash = "M4.500 5h15a1 1 0 0 1 1 1v2.500a1 1 0 0 1-1 1h-15a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM5.500 9.500V18a1.500 1.500 0 0 0 1.500 1.500h10a1.500 1.500 0 0 0 1.500-1.500V9.500M10 13.500h4",
    Zip = "M12 3v6M9 6l3 3 3-3M12 21v-6M9 18l3-3 3 3M4 12h16", Pin = "M12 17v5M9 3h6l-1 7 3 3v2H7v-2l3-3z",
    Chats = "M4 5h12v9H9l-4 3v-3H4zM19 9h1v9h-1v3l-4-3h-4",
    Sun = "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2v2M12 20v2M4 12H2M22 12h-2M5 5l1.500 1.500M17.500 17.500L19 19M19 5l-1.500 1.500M6.500 17.500L5 19",
    Moon = "M20 14a8 8 0 1 1-10-10a6.500 6.500 0 0 0 10 10z",
    Lines = "M5 6h14M5 10h14M5 14h14M5 18h8", Paper = "M6 3h8l5 5v13H6zM14 3v5h5M9.500 12.500h6M9.500 16.500h6", Table = "M4 5h16v14H4zM4 10h16M4 14.500h16M10 5v14", Film = "M4 5h16v14H4zM10 9l5 3-5 3z",
    Sound = "M9 18V6l11-2v12M9 18a2.500 2.500 0 1 1-5 0a2.500 2.500 0 0 1 5 0zM20 16a2.500 2.500 0 1 1-5 0a2.500 2.500 0 0 1 5 0z", Box = "M3 4h18v4H3zM5 8v12h14V8M10 12h4", Font = "M5 19l6-14h2l6 14M7.500 14h9",
    Robot = "M12 7V4M7 7.500h10a2.500 2.500 0 0 1 2.500 2.500v6.500a2.500 2.500 0 0 1-2.500 2.500H7a2.500 2.500 0 0 1-2.500-2.500V10a2.500 2.500 0 0 1 2.500-2.500zM9.500 12v2.200M14.500 12v2.200M1.800 12v3M22.200 12v3", Fork = "M3 12h5c4 0 3.500-6 8-6h4M8 12c4 0 3.500 6 8 6h4M17.500 3l3 3-3 3M17.500 15l3 3-3 3", Pause = "M9 5.500v13M15 5.500v13",
    Wrench = "M17.28 3.80L15 9L20.20 6.72A4.9 4.9 0 0 1 15.00 13.25L6.9 19.5a2.4 2.4 0 0 1-3.4-3.4L10.75 9.00A4.9 4.9 0 0 1 17.28 3.80z",
    All = "M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2M9 9h6v6H9z",
    Person = "M12 4.500a3.700 3.700 0 1 0 0 7.400a3.700 3.700 0 0 0 0-7.400zM4.800 20c.6-3.600 3.400-5.300 7.200-5.300s6.600 1.700 7.200 5.300",
    Atom = "M12 12h.01M19.35 19.35C17.75 20.96 13.16 18.96 9.1 14.9C5.04 10.84 3.04 6.25 4.65 4.65C6.25 3.04 10.84 5.04 14.9 9.1C18.96 13.16 20.96 17.75 19.35 19.35zM19.35 4.65C20.96 6.25 18.96 10.84 14.9 14.9C10.84 18.96 6.25 20.96 4.65 19.35C3.04 17.75 5.04 13.16 9.1 9.1C13.16 5.04 17.75 3.04 19.35 4.65z",
    // As on git's own sign, in lines.
    Git = "M9.80 3.20C11.12 1.88 12.88 1.88 14.20 3.20L20.80 9.80C22.12 11.12 22.12 12.88 20.80 14.20L14.20 20.80C12.88 22.12 11.12 22.12 9.80 20.80L3.20 14.20C1.88 12.88 1.88 11.12 3.20 9.80zM10.500 9.500v6M10.500 9.500l3.500 3.500M10.5 8.0a0.6 0.6 0 1 0 0 1.2a0.6 0.6 0 0 0 0-1.2zM10.5 15.0a0.6 0.6 0 1 0 0 1.2a0.6 0.6 0 0 0 0-1.2zM14.2 12.6a0.6 0.6 0 1 0 0 1.2a0.6 0.6 0 0 0 0-1.2z",
    Key = "M8 11a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM11 12.200L20 4M16.500 7.500l3 3",
}

/// How often a sign that turns is another one, and how long all the way round takes.
pub const TURNS: u32 = 24;
pub const TURN: u32 = 800;

/// The signs that have been drawn, by size. Their numbers begin where the pictures' own ones can't be.
#[derive(Default)]
pub struct Signs { fills: RefCell<HashMap<(*const u8, u32), Rc<Pixels>>>, drawn: RefCell<HashMap<(Sign, u32), Rc<Pixels>>>, spins: RefCell<HashMap<(u32, u32), Rc<Pixels>>>, corners: RefCell<HashMap<(bool, bool, u32, u32), Rc<Pixels>>>, next: std::cell::Cell<u32>, /** The last line at a slant, and how much of it there was. */ slant: RefCell<Option<(String, Style, usize, Rc<Pixels>)>> }
impl Signs {
    fn id(&self) -> u32 { let n = self.next.get() + 1; self.next.set(n); n }
    pub fn get(&self, s: Sign, px: u32) -> Rc<Pixels> {
        self.drawn.borrow_mut().entry((s, px)).or_insert_with(|| {
            let v = path(s.lines());
            let width = if s == Sign::More { 3.4 } else { 1.9 };
            Rc::new(symbol(self.id(), px, 24.0, &v.iter().map(|l| (&l[..], width)).collect::<Vec<_>>()))
        }).clone()
    }
    /// Something that's filled, like a logo. It's told from others by where its outline is written down.
    pub fn filled(&self, d: &'static str, px: u32) -> Rc<Pixels> {
        let mut v = self.fills.borrow_mut();
        if v.len() >= MOST { v.clear(); }
        v.entry((d.as_ptr(), px)).or_insert_with(|| Rc::new(Pixels { id: self.id(), w: px, h: px, mask: true, data: fill(&path(d), px, 24.0).into(), apart: None })).clone()
    }
    /// A quarter of a ring, turned by so many steps.
    pub fn spin(&self, step: u32, px: u32) -> Rc<Pixels> {
        self.spins.borrow_mut().entry((step % TURNS, px)).or_insert_with(|| Rc::new(symbol(self.id(), px, 24.0, &[(&arc((step % TURNS) as f32 / TURNS as f32 - 0.25, 0.25, 8.0), 2.8)]))).clone()
    }
    /// Where a line turns from up or down to a side, in a square of so many pixels whose edges it lies along: its right one or its left one, and its bottom or its top.
    pub fn corner(&self, right: bool, low: bool, px: u32, line: u32) -> Rc<Pixels> {
        self.corners.borrow_mut().entry((right, low, px, line)).or_insert_with(|| {
            let (all, r) = (px as f32, px as f32 - line as f32 / 2.0);
            let v: Vec<[f32; 2]> = (0..=24).map(|i| { let (s, c) = (i as f32 / 24.0 * std::f32::consts::FRAC_PI_2).sin_cos(); [if right { r * c } else { all - r * c }, if low { r * s } else { all - r * s }] }).collect();
            Rc::new(symbol(self.id(), px, all, &[(&v, line as f32)]))
        }).clone()
    }
    /// Lets go of all that can be drawn again. Their numbers aren't used twice.
    pub fn forget(&self) { self.drawn.borrow_mut().clear(); self.spins.borrow_mut().clear(); self.fills.borrow_mut().clear(); self.corners.borrow_mut().clear(); self.slant.take(); }
    /// A line of text at a slant, `EDGE` pixels from the left and as high as a line. There's only one at a time. What has colours of its own in it stands upright, and is for the painter as it is, from the same corner without the edge.
    pub fn slant(&self, p: &mut Painter, s: &str, st: Style) -> (Rc<Pixels>, Vec<Quad>) {
        let (line, (up, high)) = (p.line(s, st), p.fonts.line(st));
        let (from, clip, up) = (p.quads.len(), std::mem::replace(&mut p.clip, [-1e6, -1e6, 1e6, 1e6]), up.round());
        p.text(&line, st, 0.0, up, [255; 4]);
        p.clip = clip;
        let (v, own): (Vec<Quad>, Vec<Quad>) = p.quads.split_off(from).into_iter().partition(|q| q.kind == Kind::Mask);
        if let Some(o) = &*self.slant.borrow() && o.0 == s && o.1 == st && o.2 == v.len() { return (o.3.clone(), own); }
        let (w, h) = (line.width.ceil() as usize + 2 * EDGE, high.ceil() as usize);
        let (mut data, size) = (vec![0u8; w * h], p.masks.size as usize);
        for q in &v {
            let [u, t, qw, qh] = q.uv.map(|v| v as usize);
            for y in 0..qh {
                let to = q.rect[1] + y as f32;
                if to < 0.0 || to as usize >= h { continue; }
                // Every row is moved by a part of a pixel more than the one below it, and covers a part of two then.
                let x = q.rect[0] + EDGE as f32 + (up - to - 0.5) * SLANT;
                let (first, part) = (x.floor(), x - x.floor());
                for i in 0..qw {
                    let c = p.masks.data[(t + y) * size + u + i] as f32;
                    for (at, c) in [(first + i as f32, c * (1.0 - part)), (first + i as f32 + 1.0, c * part)] { if at >= 0.0 && (at as usize) < w { let o = &mut data[to as usize * w + at as usize]; *o = o.saturating_add(c.round() as u8); } }
                }
            }
        }
        let i = Rc::new(Pixels { id: self.id(), w: w as u32, h: h as u32, mask: true, data: data.into(), apart: None });
        *self.slant.borrow_mut() = Some((s.into(), st, v.len(), i.clone()));
        (i, own)
    }
}
/// How far a line at a slant leans over, and how much room is around it for that.
const SLANT: f32 = 0.2;
pub const EDGE: usize = 4;
/// No more filled ones are kept than this.
const MOST: usize = 256;
/// How much of each pixel is inside of some lines, each of which goes back to where it began. What's gone round twice is inside too, and what's gone round the other way within it isn't.
fn fill(lines: &[Vec<[f32; 2]>], px: u32, of: f32) -> Vec<u8> {
    let (n, k) = (px as usize, px as f32 / of);
    // Each line adds what it covers of the pixels it crosses, and all to the right of it follows from the sum along the row.
    let mut sum = vec![0.0f32; (n + 2) * n];
    for l in lines { for i in 0..l.len() {
        let (a, b) = (l[i].map(|v| v * k), l[(i + 1) % l.len()].map(|v| v * k));
        if a[1] == b[1] { continue; }
        let (way, a, b) = if a[1] < b[1] { (1.0, a, b) } else { (-1.0, b, a) };
        let by = (b[0] - a[0]) / (b[1] - a[1]);
        for y in (a[1].max(0.0) as usize)..(b[1].ceil().max(0.0) as usize).min(n) {
            let (from, to) = (a[1].max(y as f32), b[1].min(y as f32 + 1.0));
            let tall = to - from;
            if tall <= 0.0 { continue; }
            let at = |y: f32| (a[0] + (y - a[1]) * by).clamp(0.0, n as f32);
            let (x0, x1) = { let (p, q) = (at(from), at(to)); (p.min(q), p.max(q)) };
            let row = &mut sum[y * (n + 2)..][..n + 2];
            // How much is to the right of the line and to the left of here.
            let left = |x: f32| if x <= x0 { 0.0 } else if x < x1 { (x - x0) * (x - x0) / (2.0 * (x1 - x0)) } else { x - (x0 + x1) / 2.0 };
            let (mut was, last) = (0.0, x1.ceil() as usize);
            for x in x0 as usize..=last { let now = left(x as f32 + 1.0) - left(x as f32); row[x] += way * tall * (now - was); was = now; }
        }
    } }
    let mut out = vec![0; n * n];
    for y in 0..n { let mut at = 0.0; for x in 0..n { at += sum[y * (n + 2) + x]; out[y * n + x] = (at.abs().min(1.0) * 255.0).round() as u8; } }
    out
}
fn arc(from: f32, part: f32, r: f32) -> Vec<[f32; 2]> { if part <= 0.0 { return vec![]; } (0..=32).map(|i| { let (y, x) = ((from + part * i as f32 / 32.0) * std::f32::consts::TAU).sin_cos(); [12.0 + r * x, 12.0 + r * y] }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_is_inside_is_filled() {
        let q = |d: &str, px| fill(&path(d), px, 4.0);
        assert_eq!(q("M1 1h2v2H1z", 4), [0, 0, 0, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 0, 0, 0]);
        // Half of a pixel, and one side at a slant.
        assert_eq!(q("M.5 0H4V4H.5z", 4)[..4], [128, 255, 255, 255]);
        assert_eq!(q("M0 0L4 4H0z", 4), [128, 0, 0, 0, 255, 128, 0, 0, 255, 255, 128, 0, 255, 255, 255, 128]);
        assert_eq!(q("M0 0L4 2V4H0z", 4)[..8], [191, 64, 0, 0, 255, 255, 191, 64]);
        // Round twice is still inside, and round the other way isn't.
        assert_eq!(q("M0 0h4v4H0zM1 1h2v2H1z", 4)[5], 255);
        assert_eq!(q("M0 0h4v4H0zM1 1v2h2V1z", 4)[5], 0);
        // What reaches past the edges is cut off there.
        assert_eq!(q("M-9 -9H9V9H-9z", 4), [255; 16]);
    }
    #[test]
    fn every_sign_shows() {
        let s = Signs::default();
        for i in ALL { assert!(s.get(*i, 17).data.iter().any(|b| *b > 200), "{i:?}"); }
        // At both ends it's as wide as the line that goes on there, and on the same pixels.
        let c = s.corner(true, true, 8, 2);
        assert!((0..8).all(|i| [c.data[i], c.data[i * 8]].iter().all(|v| if i >= 6 { *v > 240 } else { *v < 16 })), "{:?}", &c.data[..]);
        assert!(s.get(Sign::Plus, 17).id != s.get(Sign::Close, 17).id && s.get(Sign::Plus, 17).id == s.get(Sign::Plus, 17).id);
    }
}
