//! Things on their way: how far something is open, and what's behind the one that's chosen, which goes from one to the next.
//! They go on by the frame and not by the clock. A frame that took long to draw doesn't use up what there was to be seen.

use std::collections::HashMap;

use qingqi::el::{Color, El, col, el};

/// No frame counts for more than this, in seconds.
pub const STEP: f32 = 0.024;
/// Quick at first, and slow at last.
pub fn ease(t: f32) -> f32 { 1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3) }

#[derive(Clone, Copy, Debug)]
pub struct Bend { from: f32, to: f32, t: f32, long: f32 }
impl Bend {
    /// It takes this many seconds, however far it is.
    pub fn new(at: f32, long: f32) -> Self { Bend { from: at, to: at, t: 1.0, long } }
    /// From wherever it is now.
    pub fn go(&mut self, to: f32) { if to != self.to { (self.from, self.to, self.t) = (self.now(), to, if qingqi::design::motion() { 0.0 } else { 1.0 }); } }
    pub fn put(&mut self, at: f32) { *self = Bend::new(at, self.long); }
    pub fn end(&self) -> f32 { self.to }
    pub fn now(&self) -> f32 { if self.t >= 1.0 { self.to } else { self.from + (self.to - self.from) * ease(self.t) } }
    pub fn moving(&self) -> bool { self.t < 1.0 }
    pub fn step(&mut self, dt: f32) { self.t = if self.long > 0.0 { (self.t + dt.min(STEP) / self.long).min(1.0) } else { 1.0 }; }
    pub fn lasts(&mut self, long: f32) { self.long = long; }
}

/// What lies behind the one that's chosen of several. It's put into what holds them, before them, and gets its place once that's known.
pub fn mark<S>(group: &str, chosen: Option<&str>, round: f32, color: Color) -> El<S> { el().key(format!("{MARK}{group}\u{1}{}", chosen.unwrap_or_default())).pin(Some(0.0), Some(0.0), None, None).size(0.0, 0.0).radius(round).fill(color) }
const MARK: &str = "mark\u{1}";

struct One { key: String, from: [f32; 4], to: [f32; 4], t: f32, shown: f32, used: bool, /** It was in sight. */ seen: bool, /** It was in something that scrolls. */ inside: bool }
/// Farther than this it doesn't slide, but is there.
const FAR: f32 = 200.0;
/// Where one is, and between which heights it's in sight there.
fn place_of<S>(e: &El<S>, key: &str, clip: (f32, f32)) -> Option<([f32; 4], (f32, f32))> {
    if e.key == key { return Some((e.rect, clip)); }
    let c = if e.scroll.is_some() { (clip.0.max(e.rect[1]), clip.1.min(e.rect[1] + e.rect[3])) } else { clip };
    e.kids.iter().find_map(|k| place_of(k, key, c))
}
/// Where all of them are.
#[derive(Default)]
pub struct Marks(HashMap<String, One>);
impl Marks {
    /// Puts every one of them where it is by now, `long` seconds from one place to the next. True while one still moves.
    pub fn place<S>(&mut self, e: &mut El<S>, dt: f32, long: f32) -> bool {
        for o in self.0.values_mut() { o.used = false; }
        let moves = self.within(e, dt.min(STEP), long);
        self.0.retain(|_, o| o.used);
        moves
    }
    fn within<S>(&mut self, e: &mut El<S>, dt: f32, long: f32) -> bool {
        let mut moves = false;
        for i in 0..e.kids.len() {
            let Some((group, key)) = e.kids[i].key.strip_prefix(MARK).and_then(|k| k.split_once('\u{1}')).map(|(g, k)| (g.to_owned(), k.to_owned())) else { moves |= self.within(&mut e.kids[i], dt, long); continue };
            let (r, at) = (e.rect, e.scroll.unwrap_or(0.0));
            // Where the chosen one is, from the corner of what holds it all.
            let found = if key.is_empty() { None } else { e.kids.iter().find_map(|k| place_of(k, &key, (f32::MIN, f32::MAX))) };
            let to = found.map(|(q, _)| [q[0] - r[0], q[1] - r[1] + at, q[2], q[3]]);
            // Something above it that scrolls may hide it.
            let sight = found.map_or((f32::MIN, f32::MAX), |f| f.1);
            let seen = found.is_some_and(|(q, c)| q[1] + q[3] > c.0 && q[1] < c.1);
            let motion = qingqi::design::motion() && long > 0.0;
            let old = self.0.get(&group).is_some();
            let o = self.0.entry(group).or_insert_with(|| One { key: key.clone(), from: to.unwrap_or_default(), to: to.unwrap_or_default(), t: 1.0, shown: to.is_some() as u8 as f32, used: true, seen, inside: sight.1 < f32::MAX });
            o.used = true;
            if let Some(to) = to {
                if o.shown <= 0.0 && old { (o.from, o.to, o.t) = (to, to, 1.0); }
                else if o.key != key { let from = o.now(); (o.from, o.to, o.t) = if seen && o.seen && o.inside == (sight.1 < f32::MAX) && (from[1] - to[1]).abs() < FAR { (from, to, 0.0) } else { (to, to, 1.0) }; }
                // The same one is elsewhere: it isn't left behind.
                else if o.to != to { let by: [f32; 4] = std::array::from_fn(|i| to[i] - o.to[i]); o.from = std::array::from_fn(|i| o.from[i] + by[i]); o.to = to; }
                (o.key, o.seen, o.inside) = (key, seen, sight.1 < f32::MAX);
            }
            let want = to.is_some() as u8 as f32;
            if motion { o.t = (o.t + dt / long).min(1.0); o.shown = if want > o.shown { (o.shown + dt / 0.12).min(1.0) } else { (o.shown - dt / 0.12).max(want) }; } else { (o.t, o.shown) = (1.0, want); }
            moves |= o.t < 1.0 || o.shown != want;
            let q = o.now();
            let mut m = std::mem::replace(&mut e.kids[i], col()).shown(o.shown);
            // Laid out once more, as what's left of something that has closed is, it's in the same place.
            m = m.pin(Some(q[0]), Some(q[1]), None, None).size(q[2], q[3]);
            m.rect = [r[0] + q[0], r[1] + q[1] - at, q[2], q[3]];
            if o.t >= 1.0 { let (a, z) = (m.rect[1].max(sight.0), (m.rect[1] + m.rect[3]).min(sight.1)); m.rect[1] = a; m.rect[3] = (z - a).max(0.0); }
            e.kids[i] = m;
        }
        moves
    }
}
impl One { fn now(&self) -> [f32; 4] { let t = ease(self.t); std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t) } }

/// Has something that's laid out be somewhere else, with all that's in it.
pub fn shift<S>(e: &mut El<S>, x: f32, y: f32) { e.rect[0] += x; e.rect[1] += y; if let Some(f) = &mut e.field { f.caret[0] += x; f.caret[1] += y; } for k in &mut e.kids { shift(k, x, y); } }
/// The one with this key, to be changed.
pub fn find<'a, S>(e: &'a mut El<S>, key: &str) -> Option<&'a mut El<S>> { if e.key == key { return Some(e); } e.kids.iter_mut().find_map(|k| find(k, key)) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_slow_frame_takes_nothing_away() {
        let mut b = Bend::new(0.0, 0.24);
        assert!(!b.moving() && b.end() == 0.0);
        // Other tests have nothing move, for all of the program.
        (b.from, b.to, b.t) = (0.0, 1.0, 0.0);
        b.step(3.0);
        assert!(b.moving() && b.now() < 0.3, "{}", b.now());
        for _ in 0..10 { b.step(3.0); }
        assert!(!b.moving() && b.now() == 1.0);
    }
    #[test]
    fn marks_are_behind_what_is_chosen() {
        let list = |on: Option<&str>, at: f32| { let mut e: El<u8> = col().scroll(at).child(mark("g", on, 1.0, [9; 4])).children(["a", "b", "c"].map(|k| el().key(k).size(50.0, 20.0))); let mut p = qingqi::paint::Painter::new("sans-serif"); e.layout(&mut p, 1.0, [10.0, 5.0, 50.0, 30.0]); e };
        let mut m = Marks::default();
        for (on, at, y) in [("a", 0.0, 5.0), ("c", 0.0, 45.0), ("c", 10.0, 35.0)] { let mut e = list(Some(on), at); for _ in 0..40 { e = list(Some(on), at); m.place(&mut e, 0.02, 0.1); } assert_eq!(e.kids[0].rect, [10.0, y, 50.0, 20.0]); }
        let mut e = list(None, 0.0);
        m.place(&mut e, 0.02, 0.1);
        shift(&mut e, 1.0, 2.0);
        assert!(find(&mut e, "b").is_some_and(|e| e.rect[..2] == [11.0, 27.0]) && find(&mut e, "z").is_none());
    }
}
