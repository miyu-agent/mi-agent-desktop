//! The signs on buttons, in menus and along the line of time: lines on an area of 24 by 24, written as SVG does.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use qingqi::paint::Pixels;
use qingqi::widgets::{path, symbol};

macro_rules! signs { ($($name:ident = $d:literal,)*) => {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub enum Sign { $($name),* }
    impl Sign { fn lines(self) -> &'static str { match self { $(Sign::$name => $d),* } } }
    #[cfg(test)] const ALL: &[Sign] = &[$(Sign::$name),*];
} }
signs! {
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
    Zip = "M12 3v6M9 6l3 3 3-3M12 21v-6M9 18l3-3 3 3M4 12h16", Pin = "M12 17v5M9 3h6l-1 7 3 3v2H7v-2l3-3z",
    Chats = "M4 5h12v9H9l-4 3v-3H4zM19 9h1v9h-1v3l-4-3h-4",
    Sun = "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2v2M12 20v2M4 12H2M22 12h-2M5 5l1.500 1.500M17.500 17.500L19 19M19 5l-1.500 1.500M6.500 17.500L5 19",
    Moon = "M20 14a8 8 0 1 1-10-10a6.500 6.500 0 0 0 10 10z",
}

/// How often a sign that turns is another one, and how long all the way round takes.
pub const TURNS: u32 = 24;
pub const TURN: u32 = 800;

/// The signs that have been drawn, by size. Their numbers begin where the pictures' own ones can't be.
#[derive(Default)]
pub struct Signs { drawn: RefCell<HashMap<(Sign, u32), Rc<Pixels>>>, spins: RefCell<HashMap<(u32, u32), Rc<Pixels>>>, corners: RefCell<HashMap<(bool, bool, u32, u32), Rc<Pixels>>>, next: std::cell::Cell<u32> }
impl Signs {
    fn id(&self) -> u32 { let n = self.next.get() + 1; self.next.set(n); n }
    pub fn get(&self, s: Sign, px: u32) -> Rc<Pixels> {
        self.drawn.borrow_mut().entry((s, px)).or_insert_with(|| {
            let v = path(s.lines());
            let width = if s == Sign::More { 3.4 } else { 1.9 };
            Rc::new(symbol(self.id(), px, 24.0, &v.iter().map(|l| (&l[..], width)).collect::<Vec<_>>()))
        }).clone()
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
    pub fn forget(&self) { self.drawn.borrow_mut().clear(); self.spins.borrow_mut().clear(); self.corners.borrow_mut().clear(); }
}
fn arc(from: f32, part: f32, r: f32) -> Vec<[f32; 2]> { if part <= 0.0 { return vec![]; } (0..=32).map(|i| { let (y, x) = ((from + part * i as f32 / 32.0) * std::f32::consts::TAU).sin_cos(); [12.0 + r * x, 12.0 + r * y] }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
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
