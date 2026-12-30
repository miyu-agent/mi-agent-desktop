//! How commits hang together, row by row: which lines pass, begin and end beside each of them. Nothing is drawn here.

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::git::{Commit, RefKind};

/// Lines further to the right than this aren't told of, and a dot out there is on this lane.
const LAST: usize = 255;
/// A lane and its colour stand together. Colour 0 is the line of what's checked out, and the others get 1 to 7 in turn.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Row { pub lane: u8, pub color: u8, /** Lines that pass by. */ pub pass: Vec<(u8, u8)>, /** One comes from above into the dot. */ pub up: bool, /** One goes on below the dot. */ pub down: bool, /** Lines from above that end in the dot. */ pub joins: Vec<(u8, u8)>, /** Lines that go from the dot down to another lane. That one may pass by already, and they come together there. */ pub leaves: Vec<(u8, u8)> }

/// The rows for these commits, where a child has to be before its parents.
pub fn rows(v: &[Commit]) -> Vec<Row> {
    // Which line has the commit that's checked out is only known when it's been reached, and by then a part of it is there already.
    let own = walk(v, None).1;
    walk(v, own).0
}
/// Lines are numbered as they begin. Also tells which one goes through the commit that's checked out.
fn walk(v: &[Commit], own: Option<u32>) -> (Vec<Row>, Option<u32>) {
    let color = |n: u32| match own { Some(o) if o == n => 0, Some(o) if o < n => ((n - 1) % 7 + 1) as u8, _ => (n % 7 + 1) as u8 };
    // The line on each lane, the lanes that wait for each commit, and the lanes to the left of the last one that have none.
    let (mut lanes, mut waits, mut free) = (Vec::<Option<u32>>::new(), HashMap::<&str, Vec<usize>>::new(), BTreeSet::new());
    let (mut out, mut next, mut now) = (Vec::with_capacity(v.len()), 0, None);
    for c in v {
        let mut row = Row::default();
        let mut mine = waits.remove(&*c.id).unwrap_or_default();
        mine.sort_unstable();
        row.up = !mine.is_empty();
        row.pass = lanes.iter().take(LAST).enumerate().filter_map(|(i, l)| l.filter(|_| !mine.contains(&i)).map(|n| (i as u8, color(n)))).collect();
        for i in mine.iter().skip(1) {
            if let Some(n) = lanes[*i].take() && *i < LAST { row.joins.push((*i as u8, color(n))); }
            free.insert(*i);
        }
        let mut begin = |lanes: &mut Vec<Option<u32>>, free: &mut BTreeSet<usize>| {
            let i = free.pop_first().unwrap_or(lanes.len());
            if i == lanes.len() { lanes.push(None); }
            lanes[i] = Some(next);
            next += 1;
            i
        };
        let lane = mine.first().copied().unwrap_or_else(|| begin(&mut lanes, &mut free));
        let line = lanes[lane].unwrap_or(0);
        if c.refs.iter().any(|r| r.kind == RefKind::Now) { now = Some(line); }
        (row.lane, row.color) = (lane.min(LAST) as u8, color(line));
        match c.parents.first() { Some(p) => { waits.entry(p).or_default().push(lane); row.down = true; } None => { lanes[lane] = None; free.insert(lane); } }
        let mut seen = HashSet::new();
        for (k, p) in c.parents.iter().enumerate() {
            if !seen.insert(p) || k == 0 { continue; }
            let to = match waits.get(&**p) { Some(w) => w.iter().copied().min().unwrap_or(0), None => { let i = begin(&mut lanes, &mut free); waits.insert(p, vec![i]); i } };
            if to < LAST { row.leaves.push((to as u8, color(lanes[to].unwrap_or(0)))); }
        }
        // They're looked through for every row.
        while lanes.last() == Some(&None) { lanes.pop(); free.remove(&lanes.len()); }
        out.push(row);
    }
    (out, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::{Ref, order};
    /// `"m:a b*"` is a commit m with the parents a and b, and the star is on what's checked out.
    fn log(s: &str) -> Vec<Commit> {
        s.split_whitespace().fold(vec![], |mut v: Vec<Commit>, w| {
            let now = w.ends_with('*');
            let w = w.trim_end_matches('*');
            let (id, up) = w.split_once(':').unwrap_or((w, ""));
            v.push(Commit { id: id.into(), parents: up.split(',').filter(|p| !p.is_empty()).map(Into::into).collect(), refs: if now { vec![Ref { kind: RefKind::Now, name: "main".into() }] } else { vec![] }, ..Commit::default() });
            v
        })
    }
    /// What goes down from a row comes into the next one from above.
    fn fits(v: &[Row]) {
        let sorted = |mut v: Vec<(u8, u8)>| { v.sort(); v.dedup(); v };
        for (i, w) in v.windows(2).enumerate() {
            let below = sorted(w[0].pass.iter().chain(&w[0].leaves).copied().chain(w[0].down.then_some((w[0].lane, w[0].color))).collect());
            let above = sorted(w[1].pass.iter().chain(&w[1].joins).copied().chain(w[1].up.then_some((w[1].lane, w[1].color))).collect());
            assert_eq!(below, above, "{i}");
        }
        if let Some(r) = v.first() { assert!(!r.up && r.pass.is_empty() && r.joins.is_empty()); }
        for r in v {
            let mut l: Vec<u8> = r.pass.iter().chain(&r.joins).map(|p| p.0).chain([r.lane]).collect();
            l.sort();
            let n = l.len();
            l.dedup();
            assert_eq!(l.len(), n, "{r:?}");
            assert!(r.leaves.iter().all(|p| p.0 != r.lane));
        }
    }
    fn drawn(s: &str) -> Vec<Row> { let r = rows(&log(s)); fits(&r); r }
    fn row(lane: u8, color: u8, up: bool, down: bool, pass: &[(u8, u8)], joins: &[(u8, u8)], leaves: &[(u8, u8)]) -> Row { Row { lane, color, up, down, pass: pass.into(), joins: joins.into(), leaves: leaves.into() } }

    #[test]
    fn a_line_and_a_merge() {
        assert_eq!(rows(&[]), []);
        assert_eq!(drawn("c:b* b:a a"), [row(0, 0, false, true, &[], &[], &[]), row(0, 0, true, true, &[], &[], &[]), row(0, 0, true, false, &[], &[], &[])]);
        assert_eq!(drawn("m:a,x* x:o a:o o"), [
            row(0, 0, false, true, &[], &[], &[(1, 1)]), row(1, 1, true, true, &[(0, 0)], &[], &[]),
            row(0, 0, true, true, &[(1, 1)], &[], &[]), row(0, 0, true, false, &[], &[(1, 1)], &[])]);
    }
    #[test]
    fn what_is_checked_out_has_its_colour_from_the_top_of_its_line() {
        // Another branch is before it, and what it follows is ahead of it.
        let r = drawn("z:o p:h h:o* o");
        assert_eq!(r.iter().map(|r| (r.lane, r.color)).collect::<Vec<_>>(), [(0, 1), (1, 0), (1, 0), (0, 1)]);
        assert_eq!(r[3].joins, [(1, 0)]);
        // Nothing has it if what's checked out isn't there.
        assert_eq!(drawn("a:b b").iter().map(|r| r.color).collect::<Vec<_>>(), [1, 1]);
    }
    #[test]
    fn merges_that_cross_and_many_at_once() {
        // Both branches took in the other one.
        let r = drawn("m:a,b* n:b,a a:o b:o o");
        assert_eq!(r[1], row(2, 2, false, true, &[(0, 0), (1, 1)], &[], &[(0, 0)]));
        assert_eq!(r[3], row(1, 1, true, true, &[(0, 0)], &[(2, 2)], &[]));
        assert_eq!(r[4].joins, [(1, 1)]);
        let r = drawn("m:a,b,c,d* d:o c:o b:o a:o o");
        assert_eq!((&r[0].leaves[..], &r[5].joins[..]), (&[(1, 1), (2, 2), (3, 3)][..], &[(1, 1), (2, 2), (3, 3)][..]));
        // The same parent twice is one line.
        assert!(drawn("m:a,a* a")[0].leaves.is_empty());
        // Two merges with the same two parents.
        let r = drawn("t:x,y* x:a,b y:b,a a:o b:o o");
        assert_eq!((r[1].leaves.clone(), r[2].leaves.clone(), r[3].joins.len(), r[4].joins.len()), (vec![(2, 2)], vec![(0, 0)], 0, 1));
    }
    #[test]
    fn lanes_are_used_again_and_lines_without_an_end_go_on() {
        let r = drawn("m:b,x* x:b b:c,y y:c c");
        assert_eq!((r[0].leaves[0], r[2].joins[0], r[2].leaves[0]), ((1, 1), (1, 1), (1, 2)));
        // `far` isn't loaded: its line passes everything that comes.
        let r = drawn("m:a,far* a:b b:gone");
        assert_eq!((&r[2].pass[..], r[2].down), (&[(1, 1)][..], true));
    }
    #[test]
    fn children_come_first_whatever_the_time_says() {
        let ids = |s: &str| order(log(s)).iter().map(|c| c.id.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!(ids("c:b b:a a"), "c b a");
        assert_eq!(ids("a c:b x b:a y:x"), "c b a y x");
        assert_eq!(ids("o m:a,b a:o b:o z"), "m a b o z");
    }
    #[test]
    fn rows_fit_whatever_the_history() {
        let mut seed = 7u64;
        let mut dice = move |n: usize| { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; (seed % n as u64) as usize };
        for round in 0..400 {
            let n = 1 + dice(60);
            let near = 1 + dice(12);
            let mut v: Vec<Commit> = (0..n).map(|i| {
                let many = match dice(10) { 0 => 0, 1..6 => 1, 6..9 => 2, _ => 1 + dice(5) };
                // Some are further down than what's loaded.
                Commit { id: format!("{i}"), parents: (0..many).map(|_| format!("{}", i + 1 + dice(near))).collect(), ..Commit::default() }
            }).collect();
            let at = dice(n);
            v[at].refs.push(Ref { kind: RefKind::Now, name: "main".into() });
            let r = rows(&v);
            fits(&r);
            assert_eq!((r.len(), r[at].color), (n, 0), "{round}");
            // Read in any order, it's put right.
            for i in 0..n { let j = dice(n); v.swap(i, j); }
            let v = order(v);
            assert_eq!(v.len(), n);
            for (i, c) in v.iter().enumerate() { assert!(v[..i].iter().all(|b| !c.parents.contains(&b.id))); }
            fits(&rows(&v));
        }
    }
    #[test]
    fn a_great_many_lanes() {
        let one = |i: usize, up: Vec<String>| Commit { id: format!("{i}"), parents: up, ..Commit::default() };
        let v: Vec<Commit> = (0..10_000).map(|i| one(i, vec![format!("gone{i}"), format!("lost{i}")])).chain([one(20_000, (0..10_000).map(|i| format!("gone{i}")).collect())]).collect();
        let t = std::time::Instant::now();
        let r = rows(&v);
        eprintln!("10001 commits, 20000 lanes: {:?}", t.elapsed());
        assert!(r[9999].lane == 255 && r[9999].pass.len() == 255 && r[10_000].leaves.len() == 127);
        let v: Vec<Commit> = (0..10_000).map(|i| one(i, if i % 5 == 0 { vec![format!("{}", i + 1), format!("{}", i + 9)] } else { vec![format!("{}", i + 1)] })).collect();
        let t = std::time::Instant::now();
        rows(&order(v));
        eprintln!("10000 commits: {:?}", t.elapsed());
    }
}
