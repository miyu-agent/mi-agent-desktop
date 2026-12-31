//! What goes on in the background, as the tree it is: the session that's talked to, what it has begun, and what that has begun in turn.

use std::collections::BTreeSet;

use qingqi::el::{self, Cut, col, picture, row, text};
use qingqi::keys::{Key, Mods};
use qingqi::window::Window;

use crate::app::{App, Do, Focus};
use crate::bend::mark;
use crate::desk::{Goes, Job, Session};
use crate::panel::{Tab, about};
use crate::signs::Sign;
use crate::view::El;
use crate::words::tr;

/// How high a row is, how far a level is in, and how many levels are drawn as such.
const HIGH: f32 = 32.0;
const STEP: f32 = 18.0;
const DEEP: usize = 4;
/// How round the lines turn.
const TURN: f32 = 6.0;
/// How much room there is for what one used, and for how long.
const TOKENS: f32 = 44.0;
const TIME: f32 = 52.0;
/// The one row that isn't a task.
pub const MAIN: &str = "job-main";

/// What a row stands for. A task says whether there's something below it, whether that's shown, and how many below still run if it isn't. Those that are over and have nothing to say share one row, unless it's only one.
#[derive(Clone, Debug, PartialEq)]
pub enum What<'a> { Main, Task { job: &'a Job, kids: bool, open: bool, more: usize }, Over { of: &'a str, n: usize, open: bool } }
#[derive(Clone, Debug, PartialEq)]
pub struct Line<'a> { pub deep: usize, pub what: What<'a> }
impl Line<'_> {
    pub fn key(&self) -> String { match &self.what { What::Main => MAIN.into(), What::Task { job, .. } => format!("job-{}", job.id), What::Over { of, .. } => format!("over-{of}") } }
}

struct Trees<'a> { all: &'a [Job], flip: &'a BTreeSet<String>, out: Vec<Line<'a>> }
impl<'a> Trees<'a> {
    fn under(&self, of: Option<&str>) -> Vec<&'a Job> {
        // The newest are first.
        self.all.iter().rev().filter(|j| match (&j.parent, of) { (Some(p), Some(o)) => p == o, (Some(p), None) => !self.all.iter().any(|x| x.id == *p), (None, o) => o.is_none() }).collect()
    }
    /// How many of all that's below still run.
    fn alive(&self, j: &Job, deep: usize) -> usize { if deep > 60 { return 0; } self.all.iter().filter(|c| c.parent.as_deref() == Some(&j.id)).map(|c| (c.goes == Goes::Runs) as usize + self.alive(c, deep + 1)).sum() }
    fn is_live(&self, j: &Job) -> bool { j.goes == Goes::Runs || self.alive(j, 0) > 0 }
    fn turned(&self, key: String, open: bool) -> bool { open != self.flip.contains(&key) }
    fn level(&mut self, of: Option<&'a str>, deep: usize, calm: bool) {
        if deep > 60 { return; }
        let (live, rest): (Vec<_>, Vec<_>) = self.under(of).into_iter().partition(|j| self.is_live(j));
        let (over, bad): (Vec<_>, Vec<_>) = rest.into_iter().partition(|j| j.goes == Goes::Done);
        for j in live.into_iter().chain(bad) { self.one(j, deep, calm); }
        if calm || over.len() < 2 { for j in over { self.one(j, deep, true); } return; }
        let of = of.unwrap_or("");
        let open = self.turned(format!("over-{of}"), false);
        self.out.push(Line { deep, what: What::Over { of, n: over.len(), open } });
        if open { for j in over { self.one(j, deep + 1, true); } }
    }
    /// One with nothing left to do below it is folded at first.
    fn one(&mut self, j: &'a Job, deep: usize, calm: bool) {
        let kids = self.all.iter().any(|c| c.parent.as_deref() == Some(&j.id));
        let alive = self.alive(j, 0);
        let open = kids && self.turned(format!("job-{}", j.id), j.goes == Goes::Runs || alive > 0);
        self.out.push(Line { deep, what: What::Task { job: j, kids, open, more: if open { 0 } else { alive } } });
        if open { self.level(Some(&j.id), deep + 1, calm || j.goes != Goes::Runs && alive == 0); }
    }
}
/// The rows, from top to bottom. What still runs comes first in every level.
pub fn lines<'a>(all: &'a [Job], flip: &'a BTreeSet<String>) -> Vec<Line<'a>> {
    let mut t = Trees { all, flip, out: vec![Line { deep: 0, what: What::Main }] };
    t.level(None, 1, false);
    t.out
}
/// Which levels go on below each of the rows, by bits.
fn rails(deep: &[usize]) -> Vec<u32> {
    let (mut on, mut v) = (0u32, vec![0; deep.len()]);
    for (i, d) in deep.iter().enumerate().rev() { v[i] = on; on = on & ((1 << d) - 1) | 1 << d; }
    v
}
/// The row for a task, or the one that it's folded into.
pub fn shown<'a>(all: &[Job], lines: &'a [Line], id: &str) -> Option<&'a Line<'a>> {
    let mut id = id.to_owned();
    for _ in 0..60 {
        if let Some(l) = lines.iter().find(|l| matches!(&l.what, What::Task { job, .. } if job.id == id)) { return Some(l); }
        let up = all.iter().find(|j| j.id == id)?.parent.clone().unwrap_or_default();
        if let Some(l) = lines.iter().find(|l| matches!(&l.what, What::Over { of, .. } if *of == up)) { return Some(l); }
        id = up;
    }
    None
}

impl App {
    pub fn tasks(&self, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Some(s) = self.desk.root() else { return col() };
        if s.tasks.is_empty() { return self.nothing(tr("没有后台任务\n后台命令和子代理会显示在这里"), None); }
        let v = lines(&s.tasks, &self.panel.flip);
        let most = if w < 340.0 { DEEP - 1 } else { DEEP };
        let go = rails(&v.iter().map(|l| l.deep.min(most)).collect::<Vec<_>>());
        let agent = self.desk.current().and_then(|c| c.agent.as_ref()).map(|a| a.1.clone());
        let on = match &agent { Some(a) => shown(&s.tasks, &v, a).map(Line::key), None => Some(MAIN.into()) };
        let mut e = col().w_full().grow(1.0).key("tasks").px(8.0).pb(14.0).scroll(self.panel.scroll.at).child(mark("agents", Some(on.as_deref().unwrap_or("")), l.r6 + 2.0, t.pick));
        for (i, x) in v.iter().enumerate() {
            let next = v.get(i + 1).is_some_and(|n| n.deep > x.deep);
            e = e.child(self.limb(s, x, most, go[i], next, on.as_deref() == Some(&x.key()), w - 16.0));
        }
        if s.lost_tasks > 0 { e = e.child(row().w_full().h(30.0).px(10.0).center_y().child(self.small(tr!("更早的 {} 个没有列出", s.lost_tasks), t.faint))); }
        e
    }
    /// One row with the lines that lead to it, and what it wrote if that's wanted.
    fn limb(&self, s: &Session, x: &Line, most: usize, go: u32, next: bool, on: bool, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let key = x.key();
        let deep = x.deep.min(most);
        // The middle of what's above a level, where the line down from it is.
        let at = |level: usize| 17.0 + (level.max(1) - 1) as f32 * STEP;
        let rail = crate::look::a(t.ink, 0.24);
        let one = |x: f32, y: f32, w: f32, h: f32| el::el().pin(Some(x), Some(y), None, None).size(w, h).fill(rail);
        let mid = HIGH / 2.0;
        let mut e = row().key(&*key).w_full().h(HIGH).pr(4.0).radius(l.r6 + 2.0).center_y().hover(if on { [0; 4] } else { t.over });
        if self.panel.at.as_ref() == Some(&key) && self.focus == Focus::Tree { e = e.border(t.accent); }
        for i in 1..deep { if go & 1 << i != 0 { e = e.child(one(at(i), 0.0, 1.0, HIGH)); } }
        let leaf = !matches!(&x.what, What::Task { kids: true, .. } | What::Over { .. }) && !matches!(&x.what, What::Task { job, .. } if !job.agent);
        if deep > 0 {
            let to = at(deep + 1) + if leaf { 6.0 } else { -7.0 };
            if go & 1 << deep != 0 { e = e.child(one(at(deep), 0.0, 1.0, HIGH)).child(one(at(deep), mid, to - at(deep), 1.0)); }
            else {
                let line = self.k.round().max(1.0) as u32;
                e = e.child(one(at(deep), 0.0, 1.0, mid - TURN + 1.0)).child(picture(Some(self.signs.corner(false, true, (TURN * self.k).round() as u32, line)), TURN, rail).pin(Some(at(deep)), Some(mid - TURN + 1.0), None, None))
                    .child(one(at(deep) + TURN, mid, to - at(deep) - TURN, 1.0));
            }
        }
        if next { let y = if deep == 0 { mid + 10.0 } else { mid + 8.0 }; e = e.child(one(at(deep + 1), y, 1.0, HIGH - y)); }
        // The way to what's below, then what it is.
        let turn = |open: bool| row().w(16.0).h(HIGH).center().child(self.sign(if open { Sign::Down } else { Sign::Right }, 12.0, t.dim));
        let inner = if deep == 0 { 9.0 } else { at(deep + 1) - 8.0 };
        e = e.child(el::el().w(inner));
        let press = |act: Do| act;
        match &x.what {
            What::Main => e.label(tr("主会话")).on_press(press(Do::Into(String::new()))).child(row().w(17.0).center().child(self.sign(Sign::Chats, 15.0, t.dim))).child(row().pl(8.0).grow(1.0).child(self.t(tr("主会话"), t.ink))),
            What::Over { n, open, .. } => e.label(tr("展开")).on_press(Do::Limb(key)).child(turn(*open)).child(row().pl(1.0).grow(1.0).child(self.small(tr!("已完成 {} 个", n), t.dim))),
            What::Task { job: j, kids, open, more } => {
                let runs = j.goes == Goes::Runs;
                let (peek, fold, stop) = (!j.agent && self.panel.open.as_ref() == Some(&j.id), format!("fold-{}", j.id), format!("stop-{}", j.id));
                let first = |s: &str| s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned();
                let title: String = if j.title.trim().is_empty() { first(&j.command) } else { first(&j.title) };
                e = e.label(&*title).on_press(if j.agent { Do::Into(j.id.clone()) } else { Do::Peek(j.id.clone()) });
                e = e.child(if !j.agent { turn(peek) } else if *kids { turn(*open).key(&*fold).label(if *open { tr("收起") } else { tr("展开") }).radius(l.r6).on_press(Do::Limb(key.clone())) } else { row().w(16.0) });
                e = e.child(row().w(17.0).center().child(self.sign(if !j.agent { Sign::Shell } else if j.fork { Sign::Fork } else { Sign::Robot }, 15.0, t.dim)));
                // What it does right now, or what there's to say about how it ended.
                let doing = if j.agent { if j.goes == Goes::Done { String::new() } else { first(&j.said) } } else if runs { let c = first(&j.command); if c == title { String::new() } else { c } } else if j.goes == Goes::Done { String::new() } else { j.said.split(crate::say::SEP).skip(j.said.contains(crate::say::SEP) as usize).collect::<Vec<_>>().join(crate::say::SEP) };
                let tokens = w >= 320.0 && j.tokens > 0;
                // It isn't begun where there's no room for a word of it.
                let room = w - inner - 41.0 - 12.0 - 26.0 - if tokens { TIME + TOKENS } else { 30.0 } - if *more > 0 { 14.0 + about(&tr!("{} 个", more), l.t4) } else { 0.0 };
                if about(&title, l.t3) > room { e = e.hint(title.clone()); }
                let mut name = row().pl(8.0).grow(1.0).gap(8.0).center_y();
                if x.deep > most { name = name.child(self.small(format!("{}›", x.deep), t.faint)); }
                name = name.child(text(title.clone(), l.t3, if j.goes == Goes::Done { t.dim } else { t.ink }).cut(Cut::End));
                // All of it, or else its first part, without a point that leads nowhere.
                let left = room - about(&title, l.t3) - 8.0;
                let doing = match doing.split_once(crate::say::SEP) { Some((a, b)) if left < about(&doing, l.t4) && left < about(a, l.t4) + about(crate::say::SEP, l.t4) + 40.0 && !b.is_empty() => a.to_owned(), _ => doing };
                if !doing.is_empty() && left >= about(&doing, l.t4).min(64.0) { let d = text(doing, l.t4, t.dim).cut(Cut::End); name = name.child(if !j.agent && runs { d.mono() } else { d }); }
                e = e.child(name).children((*more > 0).then(|| row().pl(6.0).child(self.small(tr!("{} 个", more), t.dim)))).child(el::el().w(8.0));
                let cell = |w: f32, s: String| row().w(w).h(HIGH).center_y().child(el::el().grow(1.0)).child(self.small(s, t.dim));
                if tokens { e = e.child(cell(TOKENS, crate::say::count(j.tokens))); }
                let secs = if runs { ((crate::talk::now() as i64 - j.since).max(0) / 1000) as u64 } else { j.took / 1000 };
                // Less than a second is no time.
                let time = if secs > 0 { crate::say::clock(secs) } else { String::new() };
                e = e.child(if tokens { cell(TIME, time) } else { row().h(HIGH).center_y().child(self.small(time, t.dim)) });
                let hot = [&key, &fold, &stop].iter().any(|k| **k == self.hot);
                let waits = [tr("排队中"), tr("定时继续"), tr("等待回复")].iter().position(|w| j.said.starts_with(w));
                e.child(row().w(26.0).h(HIGH).center().child(match j.goes {
                    Goes::Runs if hot => row().size(22.0, 22.0).radius(l.r6).center().key(&*stop).label(tr("停止")).hint(tr("停止")).hover(t.over).press(t.press).on_press(Do::Halt(j.id.clone())).child(el::el().size(9.0, 9.0).radius(2.0).fill(t.dim)),
                    Goes::Runs if j.agent && waits == Some(2) => self.sign(Sign::Star, 14.0, t.warn),
                    Goes::Runs if j.agent && waits.is_some() => self.sign(Sign::Clock, 14.0, t.dim),
                    Goes::Runs if j.agent && !j.works => self.sign(Sign::Pause, 14.0, t.dim),
                    Goes::Runs => self.spin(14.0),
                    Goes::Done => self.sign(Sign::Tick, 14.0, t.faint), Goes::Failed => self.sign(Sign::Close, 13.0, t.bad), Goes::Stopped => self.sign(Sign::No, 13.0, t.dim),
                }))
            }
        }.pipe(|e| {
            let What::Task { job: j, .. } = &x.what else { return e };
            if j.agent || self.panel.open.as_ref() != Some(&j.id) { return e; }
            let inner = at(deep + 1) + 9.0;
            let mut c = col().w_full().child(e).child(row().w_full().pl(inner).pt(4.0).pb(6.0).child(self.output(s, j, w - inner - 4.0)));
            for i in 1..=deep { if go & 1 << i != 0 { c = c.child(el::el().pin(Some(at(i)), Some(HIGH), None, Some(0.0)).w(1.0).fill(rail)); } }
            c
        })
    }

    /// Has the keys go through the tree, if it's there.
    pub fn tree_in(&mut self) -> bool {
        if self.panel.tab != Tab::Tasks || !self.has_out() || self.desk.root().is_none_or(|s| s.tasks.is_empty()) { return false; }
        self.panel.at = Some(self.desk.current().and_then(|c| c.agent.as_ref()).map_or(MAIN.into(), |a| format!("job-{}", a.1)));
        self.focus = Focus::Tree;
        true
    }
    pub fn in_tree(&self) -> bool { self.focus == Focus::Tree && self.panel.tab == Tab::Tasks && self.dialog.is_none() && self.picker.is_none() && self.has_out() && self.rect("tasks").is_some() }
    /// Shows what's below a row, or doesn't any more.
    pub fn limb_turn(&mut self, key: &str) { let k = key.to_owned(); if !self.panel.flip.remove(&k) { self.panel.flip.insert(k); } self.panel.at = Some(key.into()); self.focus = Focus::Tree; }
    /// What the keys do in there. False if that's for others.
    pub fn tree_key(&mut self, k: &Key, m: Mods, w: &mut Window) -> bool {
        if m.ctrl || m.alt { return false; }
        let Some(s) = self.desk.root() else { return false };
        let v = lines(&s.tasks, &self.panel.flip);
        let i = v.iter().position(|l| Some(l.key()) == self.panel.at).unwrap_or(0);
        let x = v[i].clone();
        let (key, deep) = (x.key(), x.deep);
        let (folds, open) = match &x.what { What::Main => (false, false), What::Over { open, .. } => (true, *open), What::Task { job, kids, open, .. } => if job.agent { (*kids, *open) } else { (true, self.panel.open.as_ref() == Some(&job.id)) } };
        let act = match &x.what { What::Main => Do::Into(String::new()), What::Over { .. } => Do::Limb(key.clone()), What::Task { job, .. } => if job.agent { Do::Into(job.id.clone()) } else { Do::Peek(job.id.clone()) } };
        let turn = match &x.what { What::Task { job, .. } if !job.agent => Do::Peek(job.id.clone()), _ => Do::Limb(key) };
        let halt = match &x.what { What::Task { job, .. } if job.goes == Goes::Runs => Some(Do::Halt(job.id.clone())), _ => None };
        // What's under a pointer that rests isn't what's meant now.
        self.hot.clear();
        let to = match k {
            Key::Up => i.saturating_sub(1), Key::Down => (i + 1).min(v.len() - 1), Key::Home => 0, Key::End => v.len() - 1,
            Key::Left if !open => v[..i].iter().rposition(|l| l.deep < deep).unwrap_or(0),
            Key::Right if open && v.get(i + 1).is_some_and(|l| l.deep > deep) => i + 1,
            Key::Left => { self.act(turn, w); return true; }
            Key::Right => { if folds && !open { self.act(turn, w); } return true; }
            Key::Enter => { self.act(act, w); self.focus = Focus::Tree; return true; }
            Key::Delete => { if let Some(a) = halt { self.act(a, w); } return true; }
            Key::Escape => { self.focus = Focus::Say; return true; }
            _ => { self.focus = Focus::Say; return false; }
        };
        let key = v[to].key();
        self.panel.at = Some(key.clone());
        if let (Some(r), Some(b)) = (self.rect(&key), self.rect("tasks")) { let y = r[1] - b[1] + self.panel.scroll.at; self.panel.scroll.show(y, HIGH, HIGH); }
        true
    }
}
/// Goes on with it.
trait Pipe: Sized { fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R { f(self) } }
impl Pipe for El {}

#[cfg(test)]
mod tests {
    use super::*;
    fn job(id: &str, agent: bool, goes: Goes, parent: &str) -> Job { Job { id: id.into(), agent, fork: false, title: id.into(), command: String::new(), goes, said: String::new(), since: 0, took: 0, parent: Some(parent.to_owned()).filter(|p| !p.is_empty()), session: String::new(), talks: false, works: false, tokens: 0 } }
    fn said(v: &[Line]) -> String { v.iter().map(|l| format!("{}{}", l.deep, match &l.what { What::Main => "*".into(), What::Task { job, more, .. } => if *more > 0 { format!("{}+{more}", job.id) } else { job.id.clone() }, What::Over { n, .. } => format!("#{n}") })).collect::<Vec<_>>().join(" ") }
    #[test]
    fn it_grows_from_the_session_down() {
        use Goes::*;
        let v = [job("a", true, Runs, ""), job("a1", true, Done, "a"), job("a2", true, Runs, "a"), job("a3", true, Done, "a"), job("a21", false, Runs, "a2"), job("b", true, Done, ""), job("c", false, Done, ""), job("d", true, Failed, ""), job("e", true, Done, ""), job("e1", true, Runs, "e"), job("x", false, Runs, "gone")];
        let mut f = BTreeSet::new();
        // The newest that run are first, then what went wrong, and what's done is one row. One with somebody still at it below isn't done.
        assert_eq!(said(&lines(&v, &f)), "0* 1x 1e 2e1 1a 2a2 3a21 2#2 1d 1#2");
        f.insert("over-a".into()); f.insert("job-a2".into());
        let all = lines(&v, &f);
        assert_eq!(said(&all), "0* 1x 1e 2e1 1a 2a2+1 2#2 3a3 3a1 1d 1#2");
        // What isn't seen is found where it's folded into.
        assert_eq!(["a21", "b", "a1", "none"].map(|id| shown(&v, &all, id).map(Line::key)), [Some("job-a2".into()), Some("over-".into()), Some("job-a1".into()), None]);
    }
    #[test]
    fn one_that_is_done_is_not_put_away_alone() {
        let v = [job("a", true, Goes::Done, ""), job("a1", true, Goes::Done, "a"), job("a2", true, Goes::Done, "a")];
        let mut f = BTreeSet::new();
        assert_eq!(said(&lines(&v, &f)), "0* 1a");
        f.insert("job-a".into());
        assert_eq!(said(&lines(&v, &f)), "0* 1a 2a2 2a1");
        // One that's its own parent isn't there forever.
        assert_eq!(said(&lines(&[job("a", true, Goes::Runs, "b"), job("b", true, Goes::Runs, "a")], &BTreeSet::new())), "0*");
    }
    #[test]
    fn lines_go_on_as_far_as_there_is_something() { assert_eq!(rails(&[0, 1, 2, 2, 1, 1, 2]), [0b10, 0b110, 0b110, 0b10, 0b10, 0b100, 0]); }
}
