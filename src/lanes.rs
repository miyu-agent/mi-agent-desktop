//! The lines beside the commits, on whole pixels: rows that follow each other fit together at any scale.

use qingqi::el::Color;
use qingqi::paint::Painter;

use crate::graph::Row;
use crate::look::{Tone, a, mix};
use crate::signs::Signs;

/// How far it is from one line to the next, in points.
pub const LANE: f32 = 14.0;
/// How a commit is marked: it's checked out, and no remote has it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Dot { pub now: bool, pub here: bool }

/// Everything in pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Size { /** From one lane to the next. */ pub step: i32, /** How wide a line is. */ pub line: i32, /** The square that a line turns in. */ pub turn: i32 }
pub fn size(k: f32) -> Size {
    let line = ((1.6 * k).round() as i32).max(1);
    let step = ((LANE * k).round() as i32).max(4);
    Size { step, line, turn: ((6.0 * k).round() as i32 + line).min(step) }
}
/// How many lanes these rows need.
pub fn wide(v: &[Row]) -> usize { v.iter().flat_map(|r| [r.lane].into_iter().chain(r.pass.iter().chain(&r.joins).chain(&r.leaves).map(|l| l.0))).max().map_or(0, |l| l as usize + 1) }

/// The colours of the lines. The first is that of what's checked out, and the others are quiet ones.
pub fn colors(t: &Tone) -> [Color; 8] {
    let v: [u32; 7] = if t.view[0] < 128 { [0x8fb58a, 0xc9a56e, 0xa99bd0, 0x72b0ad, 0xcf9698, 0xb0ae76, 0xb59ab2] } else { [0x55834f, 0x966f2c, 0x7362a8, 0x317c7a, 0xa5545c, 0x77742a, 0x8a5e8c] };
    let mut out = [t.accent; 8];
    // The theme's own may be too dark for something this thin.
    out[0] = mix(t.accent, t.link, 0.5);
    for (o, c) in out[1..].iter_mut().zip(v) { *o = [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]; }
    out
}

/// Draws what's beside one commit. Its row is at `x`, `y` and `h` high, all in pixels, and the lines go on for `more` below it. `n` lanes are in sight, and if there are others the last one fades away.
#[allow(clippy::too_many_arguments)]
pub fn draw(p: &mut Painter, signs: &Signs, k: f32, r: &Row, [x, y, h, more]: [i32; 4], (n, cut): (usize, bool), colors: &[Color; 8], dot: Dot) {
    let s = size(k);
    let (end, soft) = (x + n as i32 * s.step, if cut { s.step * 3 / 2 } else { 0 });
    let faint = |c: Color, x: i32| if soft == 0 { c } else { a(c, ((end - x) as f32 / soft as f32).clamp(0.0, 1.0)) };
    let c = |i: u8| colors[i as usize % 8];
    let left = |l: u8| x + l as i32 * s.step + (s.step - s.line) / 2;
    let there = |l: u8| (l as usize) < n;
    let up = |p: &mut Painter, l: u8, i: u8, a: i32, b: i32| if there(l) && b > a { p.rect([left(l) as f32, a as f32, s.line as f32, (b - a) as f32], 0.0, faint(c(i), left(l) + s.line / 2)); };
    let mid = y + (h - s.line) / 2;
    // The ring is wider, so that it's seen at once.
    let whole = |v: f32| { let d = (v * k).round() as i32; d + (d + s.line) % 2 };
    let (d, own) = (whole(if dot.now { 12.0 } else { 8.0 }), r.lane.min(n.saturating_sub(1) as u8));
    let (dx, dy) = (left(own) - (d - s.line) / 2, mid - (d - s.line) / 2);
    let across = |p: &mut Painter, i: u8, from: i32, to: i32| {
        let to = to.min(end);
        let whole = to.min(end - soft);
        if whole > from { p.rect([from as f32, mid as f32, (whole - from) as f32, s.line as f32], 0.0, c(i)); }
        let mut at = whole.max(from);
        while at < to { let w = 2.min(to - at); p.rect([at as f32, mid as f32, w as f32, s.line as f32], 0.0, faint(c(i), at + 1)); at += w; }
    };
    let bottom = y + h + more;
    for (l, i) in &r.pass { up(p, *l, *i, y, bottom); }
    for (v, low) in [(&r.joins, true), (&r.leaves, false)] {
        for (l, i) in v {
            let right = *l > r.lane;
            let at = if right { left(*l) + s.line - s.turn } else { left(*l) };
            if right { across(p, *i, dx + d, at); } else { across(p, *i, at + s.turn, dx); }
            if !there(*l) { continue; }
            let top = if low { mid + s.line - s.turn } else { mid };
            p.picture(&signs.corner(right, low, s.turn as u32, s.line as u32), [at as f32, top as f32, s.turn as f32, s.turn as f32], faint(c(*i), left(*l)));
            if low { up(p, *l, *i, y, top); } else { up(p, *l, *i, top + s.turn, bottom); }
        }
    }
    if r.up { up(p, r.lane, r.color, y, dy); }
    if r.down { up(p, r.lane, r.color, dy + d, bottom); }
    let tint = if there(r.lane) { faint(c(r.color), left(r.lane)) } else { a(c(r.color), 0.5) };
    let at = [dx, dy, d, d].map(|v| v as f32);
    if dot.now || dot.here { p.outline(at, d as f32 / 2.0, s.line as f32, tint); } else { p.rect(at, d as f32 / 2.0, tint); }
    if dot.now && !dot.here { let i = s.line * 2; p.rect([(dx + i) as f32, (dy + i) as f32, (d - i * 2) as f32, (d - i * 2) as f32], (d - i * 2) as f32 / 2.0, tint); }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The pixels of a few rows, one letter for each: which are drawn at all.
    fn seen(v: &[Row], k: f32, h: i32, more: i32, n: (usize, bool)) -> Vec<Vec<u8>> {
        let s = size(k);
        let (w, all) = ((n.0 as i32 * s.step) as usize, (h + more) as usize * v.len());
        let mut p = Painter::new("sans-serif");
        p.start(w as f32, all as f32);
        let signs = Signs::default();
        for (i, r) in v.iter().enumerate() { draw(&mut p, &signs, k, r, [0, i as i32 * (h + more), h, more], n, &[[255; 4]; 8], Dot { now: i == 0, here: i == 1 }); }
        let mut out = vec![0u32; w * all];
        p.draw(&mut out, w, [0, 0, w as i32, all as i32]);
        out.chunks(w).map(|r| r.iter().map(|c| *c as u8).collect()).collect()
    }
    #[test]
    fn rows_fit_together_at_any_scale() {
        // m took in x, which is beside a.
        let v = [
            Row { lane: 0, color: 0, down: true, leaves: vec![(1, 1)], ..Row::default() },
            Row { lane: 0, color: 0, up: true, down: true, pass: vec![(1, 1)], ..Row::default() },
            Row { lane: 0, color: 0, up: true, joins: vec![(1, 1)], ..Row::default() },
        ];
        for k in [1.0f32, 1.3, 1.5, 1.8, 2.0] { for more in [0, 37] {
            let (s, h) = (size(k), (44.0 * k).round() as i32);
            let g = seen(&v, k, h, more, (2, false));
            let x = |l: i32| (l * s.step + (s.step - s.line) / 2) as usize;
            // The second line goes from the turn in the first row to the one in the last without a gap.
            let (from, to) = (((h - s.line) / 2 + s.turn) as usize, (2 * (h + more) + (h - s.line) / 2 + s.line - s.turn) as usize);
            for y in from..to { for i in 0..s.line as usize { assert_eq!(g[y][x(1) + i], 255, "{k} {more} {y}"); } }
            // And so does the one that all of them are on, but for what's in a dot.
            for i in 0..2 { for y in (h - 4 + i * (h + more)) as usize..((i + 1) * (h + more) + 4) as usize { assert_eq!(g[y][x(0)], 255, "{k} {more} {y}"); } }
            // It turns within its square, and nothing is beside the lines.
            let mid = ((h - s.line) / 2) as usize;
            assert!(g[mid][x(1) - s.turn as usize] > 200 && g[mid][x(1) + s.line as usize - 1] < 128, "{k}");
            assert!(g[mid + s.turn as usize + 2][x(1) - 1] == 0);
        } }
    }
    #[test]
    fn what_has_no_room_fades() {
        let r = [Row { lane: 0, color: 0, down: true, pass: vec![(2, 1), (5, 2)], leaves: vec![(9, 3)], ..Row::default() }];
        let g = seen(&r, 1.0, 44, 0, (3, true));
        let row = &g[21];
        assert!(row[14] == 255 && row[30] < 200 && row[41] < 40 && row[30] > row[38], "{row:?}");
        assert_eq!((wide(&r), wide(&[])), (10, 0));
    }
}
