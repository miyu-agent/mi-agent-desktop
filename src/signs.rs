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
    More = "M12 5h.01M12 12h.01M12 19h.01", Side = "M5 4h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2zM9 4v16",
    Plus = "M12 5v14M5 12h14", Close = "M6 6l12 12M18 6L6 18", Tick = "M5 12.5l5 5L20 7", Down = "M6 9l6 6 6-6", Right = "M9 6l6 6-6 6", Below = "M9 6l6 6-6 6",
    Send = "M12 19V5M6 11l6-6 6 6", End = "M12 5v14M6 13l6 6 6-6",
    Copy = "M10 8h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2zM4 16a2 2 0 0 1-1-1.7V5a2 2 0 0 1 2-2h9.3A2 2 0 0 1 16 4",
    Undo = "M9 14L4 9l5-5M4 9h10a6 6 0 0 1 0 12h-3",
    Dir = "M4 5h5l2 3h9a1 1 0 0 1 1 1v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V6a1 1 0 0 1 1-1z", Dirs = "M4 5h5l2 3h9v3M3 19l3-8h16l-3 8z",
    Cmd = "M5 7l5 5-5 5M13 17h6", Bad = "M12 4l9 16H3zM12 10v4M12 17h.01", Set = "M4 7h9M18 7h2M4 17h2M11 17h9M15.500 5a2 2 0 1 0 0 4a2 2 0 0 0 0-4zM8.500 15a2 2 0 1 0 0 4a2 2 0 0 0 0-4z",
    Clock = "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18zM12 7v5l3 2", Bin = "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13", Pen = "M4 20l1-5L16 4l4 4L9 19z",
    File = "M6 3h8l5 5v13H6zM14 3v5h5", Pic = "M4 5h16v14H4zM4 16l5-5 4 4 2-2 5 5M15 9h.01", Bot = "M5 9h14v10H5zM12 9V5M9 13v2M15 13v2",
    Zip = "M12 3v6M9 6l3 3 3-3M12 21v-6M9 18l3-3 3 3M4 12h16", Pin = "M12 17v5M9 3h6l-1 7 3 3v2H7v-2l3-3z",
    Chats = "M4 5h12v9H9l-4 3v-3H4zM19 9h1v9h-1v3l-4-3h-4", Spark = "M12 4l1.800 5.200L19 11l-5.200 1.800L12 18l-1.800-5.200L5 11l5.200-1.800z",
    Sun = "M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8zM12 2v2M12 20v2M4 12H2M22 12h-2M5 5l1.500 1.500M17.500 17.500L19 19M19 5l-1.500 1.500M6.500 17.500L5 19",
    Moon = "M20 14a8 8 0 1 1-10-10a6.500 6.500 0 0 0 10 10z", Loop = "M4 12a8 8 0 0 1 14-5l2 2M20 4v5h-5M20 12a8 8 0 0 1-14 5l-2-2M4 20v-5h5", Dot = "M12 12h.01",
}

/// How often a sign that turns is another one, and how long all the way round takes.
pub const TURNS: u32 = 8;
pub const TURN: u32 = 800;

/// The signs that have been drawn, by size. Their numbers begin where the pictures' own ones can't be.
#[derive(Default)]
pub struct Signs { drawn: RefCell<HashMap<(Sign, u32), Rc<Pixels>>>, spins: RefCell<HashMap<(u32, u32), Rc<Pixels>>>, rings: RefCell<HashMap<(u32, u8), [Rc<Pixels>; 2]>>, next: std::cell::Cell<u32> }
impl Signs {
    fn id(&self) -> u32 { let n = self.next.get() + 1; self.next.set(n); n }
    pub fn get(&self, s: Sign, px: u32) -> Rc<Pixels> {
        self.drawn.borrow_mut().entry((s, px)).or_insert_with(|| {
            let v = path(s.lines());
            let width = if matches!(s, Sign::More | Sign::Dot) { 3.4 } else { 1.9 };
            Rc::new(symbol(self.id(), px, 24.0, &v.iter().map(|l| (&l[..], width)).collect::<Vec<_>>()))
        }).clone()
    }
    /// A quarter of a ring, turned by so many steps.
    pub fn spin(&self, step: u32, px: u32) -> Rc<Pixels> {
        self.spins.borrow_mut().entry((step % TURNS, px)).or_insert_with(|| Rc::new(symbol(self.id(), px, 24.0, &[(&arc((step % TURNS) as f32 / TURNS as f32 - 0.25, 0.25, 8.0), 2.8)]))).clone()
    }
    /// A ring, and the part of it that's full in percent.
    pub fn ring(&self, full: u8, px: u32) -> [Rc<Pixels>; 2] {
        let mut r = self.rings.borrow_mut();
        // It only ever shows one or two of them.
        if r.len() > 8 { r.clear(); }
        r.entry((px, full)).or_insert_with(|| [(0.0, 1.0), (-0.25, full.min(100) as f32 / 100.0)].map(|(a, b)| Rc::new(symbol(self.id(), px, 24.0, &[(&arc(a, b, 9.0), 3.4)])))).clone()
    }
    /// Lets go of all that can be drawn again. Their numbers aren't used twice.
    pub fn forget(&self) { self.drawn.borrow_mut().clear(); self.spins.borrow_mut().clear(); self.rings.borrow_mut().clear(); }
}
fn arc(from: f32, part: f32, r: f32) -> Vec<[f32; 2]> { if part <= 0.0 { return vec![]; } (0..=32).map(|i| { let (y, x) = ((from + part * i as f32 / 32.0) * std::f32::consts::TAU).sin_cos(); [12.0 + r * x, 12.0 + r * y] }).collect() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_sign_shows() {
        let s = Signs::default();
        for i in ALL { assert!(s.get(*i, 17).data.iter().any(|b| *b > 200), "{i:?}"); }
        assert!(s.get(Sign::Plus, 17).id != s.get(Sign::Close, 17).id && s.get(Sign::Plus, 17).id == s.get(Sign::Plus, 17).id);
        assert!(s.ring(0, 14)[1].data.iter().all(|b| *b == 0) && s.ring(50, 14)[1].data.iter().any(|b| *b > 200));
    }
}
