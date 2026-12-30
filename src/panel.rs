//! What's at the right: what goes on in the background, the repository, what's in the context, and what's looked at. Where there's no room beside the conversation, it lies over it.

use qingqi::el::{self, Cut, col, row, text};
use qingqi::scroll::Scroll;

use crate::app::{App, Do, LEAST};
use crate::bend::{Bend, mark};
use crate::changes::Bench;
use crate::desk::{Goes, Job, Session};
use crate::flow::Flow;
use crate::leaf::{Go, Leaf, Past, TURNS};
use crate::signs::Sign;
use crate::talk::clean;
use crate::view::{El, HEAD};
use crate::words::{tr, zh};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Tasks, /** The repository: what isn't committed, and what was. */ Git, File, /** What's in the context. */ Context, /** The browser. */ Web }
/// All there are, in their order, with a key, a sign, what they're called and what's said about them.
const TABS: [(Tab, &str, Sign, &str, &str); 5] = [
    (Tab::Tasks, "tab-tasks", Sign::Shell, zh!("后台"), zh!("后台命令和子代理")),
    (Tab::Git, "tab-git", Sign::Branch, zh!("Git"), zh!("Git：更改和历史")),
    (Tab::File, "tab-file", Sign::Eye, zh!("查看"), zh!("查看打开的文件和差异")),
    (Tab::Context, "tab-ctx", Sign::Stack, zh!("上下文"), zh!("上下文里有什么")),
    (Tab::Web, "tab-web", Sign::Web, zh!("浏览器"), zh!("浏览器，AI 也能操作")),
];

pub struct Panel {
    pub tab: Tab, /** The command whose output is shown, and whether all those that are over are. */ pub open: Option<String>, pub all: bool,
    pub scroll: Scroll, /** It lies over the rest. */ pub over: bool, /** How far it's out, beside the conversation and over it. */ pub slide: Bend, pub drawer: Bend,
    /** What's looked at, what was before it and after it, with how far that was scrolled, and the page one came from to all that. */ pub leaf: Option<Leaf>, pub was: Vec<(Go, f32)>, pub next: Vec<(Go, f32)>, pub from: Option<Tab>, pub flow: Flow,
    /** The turns that changed files while nothing is looked at, what they were read for, and what isn't there. So many of them are shown. */ pub past: Option<((String, usize), Vec<Past>, String)>, pub shown: usize,
    /** What the page about the repository has of its own. */ pub bench: Bench,
}
impl Panel {
    pub fn new(out: bool) -> Self { Panel { tab: Tab::Tasks, open: None, all: false, scroll: Scroll::default(), over: false, slide: Bend::new(out as u8 as f32, 0.24), drawer: Bend::new(0.0, 0.26), leaf: None, was: vec![], next: vec![], from: None, flow: Flow::default(), past: None, shown: TURNS, bench: Bench::default() } }
}

/// How wide a short text is, about: letters that fill a square, and others.
pub fn about(s: &str, size: f32) -> f32 { s.chars().map(|c| if c.is_ascii() { size * 0.58 } else { size }).sum() }

/// In which order they stand, and how far each is in: those that run come first, and what one of them has begun comes right after it. Of the commands that are over only the last is there unless `all` are wanted; how many aren't is said as well.
fn order(v: &[Job], all: bool) -> (Vec<(usize, &Job)>, usize) {
    let top = |j: &Job| j.parent.as_ref().is_none_or(|p| !v.iter().any(|o| o.id == *p));
    fn under<'a>(v: &'a [Job], j: &'a Job, deep: usize, out: &mut Vec<(usize, &'a Job)>) {
        out.push((deep, j));
        if deep < 8 { for c in v.iter().filter(|c| c.parent.as_deref() == Some(&j.id)) { under(v, c, deep + 1, out); } }
    }
    let mut out = vec![];
    for j in v.iter().filter(|j| top(j) && j.goes == Goes::Runs) { under(v, j, 0, &mut out); }
    let over: Vec<&Job> = v.iter().rev().filter(|j| top(j) && j.goes != Goes::Runs).collect();
    let (agents, commands): (Vec<&Job>, Vec<&Job>) = over.into_iter().partition(|j| j.agent);
    for j in agents { under(v, j, 0, &mut out); }
    let left = if all { 0 } else { commands.len().saturating_sub(1) };
    for j in commands.iter().take(commands.len() - left) { under(v, j, 0, &mut out); }
    (out, left)
}

impl App {
    /// How wide it is beside the conversation.
    pub fn panel_wide(&self) -> f32 { self.keep.wide.1.map_or(self.look.n.panel, f32::from).max(LEAST.1).min(if self.fits() { self.spare() } else { (self.size().0 - 48.0).max(200.0) }).round() }
    pub fn panel(&self, w: f32, h: f32) -> El {
        let (l, t, n) = (&self.look, &self.tone, &self.panel);
        // How many there are is said where that's of use.
        let many = |of: Tab| match of { Tab::Tasks => self.desk.root().map_or(0, |s| s.jobs as usize), Tab::Git => self.git.repo().map_or(0, |r| r.staged.len() + r.torn.len() + r.files.len()), _ => 0 };
        let count = |of: Tab| Some(many(of)).filter(|n| *n > 0).map(|n| if n > 999 { "999+".into() } else { n.to_string() });
        let one = |word: &str, n: &Option<String>| 14.0 + 16.0 + if word.is_empty() { 0.0 } else { 6.0 + about(word, l.t3) } + n.as_ref().map_or(0.0, |n| 5.0 + about(n, l.t4));
        // Where there isn't room for all of the words, only the one that's shown keeps its own.
        let tabs = || TABS.iter().filter(|t| t.0 != Tab::Web || self.web.is_there());
        let all = tabs().map(|t| one(tr(t.3), &count(t.0))).sum::<f32>() <= w - 12.0 - 8.0 - l.h38;
        let round = (l.r10 - 2.0).max(0.0);
        let tabs = row().child(mark("tabs", tabs().find(|t| t.0 == n.tab).map(|t| t.1), round, t.pick)).children(tabs().map(|(of, key, sign, word, hint)| {
            let (word, hint) = (tr(word), tr(hint));
            let (on, n) = (n.tab == *of, count(*of));
            let ink = if on { t.ink } else { t.dim };
            row().key(*key).label(word).hint(hint).h(l.h32).px(7.0).center_y().radius(round).hover(t.over).on_press(Do::Tab(*of)).child(self.sign(*sign, 16.0, ink)).children((all || on).then(|| row().pl(6.0).child(self.t(word, ink)))).children(n.map(|n| row().pl(5.0).child(self.small(n, if on { t.dim } else { t.faint }))))
        }));
        let head = row().w_full().h(HEAD).pl(12.0).pr(8.0).center_y().child(tabs).child(el::el().grow(1.0)).child(self.button(Sign::Aside, l.h38, l.r12, 17.0, "panel-shut", tr("收起右栏（Ctrl+Shift+B）"), Do::Panel));
        let e = col().w(w).h(h).key("panel").on_press(Do::Nothing).child(head);
        match n.tab { Tab::Git => e.child(self.changes(w, h - HEAD)), Tab::Tasks => e.child(self.tasks(w)), Tab::Context => e.child(self.context(w)), Tab::File => self.leaf(e, w, h), Tab::Web => e.child(self.web_page(w)) }
    }
    fn tasks(&self, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Some(s) = self.desk.root() else { return col() };
        let (v, left) = order(&s.tasks, self.panel.all);
        if v.is_empty() { return self.nothing(tr("没有后台任务\n后台命令和子代理会显示在这里"), None); }
        let mut e = col().w_full().grow(1.0).key("tasks").px(8.0).pb(14.0).scroll(self.panel.scroll.at);
        // Whose they are, once there's more than one to talk to.
        let now = self.desk.now.as_deref();
        if v.iter().any(|(_, j)| j.agent) {
            let on = now == Some(&s.id);
            let agent = s.tasks.iter().find(|j| self.desk.current().and_then(|c| c.agent.as_ref()).is_some_and(|a| a.1 == j.id)).map(|j| format!("job-{}", j.id));
            e = e.child(mark("agents", Some(if on { "job-main" } else { agent.as_deref().unwrap_or("") }), l.r10, t.pick));
            e = e.child(col().w_full().pb(1.0).child(row().key("job-main").label(tr("主会话")).w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(if on { [0; 4] } else { t.over }).on_press(Do::Into(String::new())).child(self.sign(Sign::Chats, 15.0, t.dim)).child(self.t(tr("主会话"), t.ink).grow(1.0))));
        }
        for (deep, j) in v { e = e.child(self.job(s, j, deep, w)); }
        if left > 0 { e = e.child(row().key("jobs-all").label(tr("展开")).w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Ended).child(self.sign(Sign::Right, 12.0, t.faint)).child(self.small(tr!("展开 {} 个已结束的命令", left), t.dim))); }
        if s.lost_tasks > 0 { e = e.child(row().w_full().h(30.0).px(10.0).center_y().child(self.small(tr!("更早的 {} 个没有列出", s.lost_tasks), t.faint))); }
        e
    }
    fn job(&self, s: &Session, j: &Job, deep: usize, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (key, stop) = (format!("job-{}", j.id), format!("stop-{}", j.id));
        let runs = j.goes == Goes::Runs;
        let hot = self.hot == key || self.hot == stop;
        let on = j.agent && self.desk.current().and_then(|c| c.agent.as_ref()).is_some_and(|a| a.1 == j.id);
        let sign = match j.goes { Goes::Runs if !j.agent || j.works => self.spin(15.0), Goes::Runs => self.sign(Sign::Clock, 15.0, t.dim), Goes::Done => self.sign(Sign::Tick, 15.0, t.dim), Goes::Failed => self.sign(Sign::Close, 14.0, t.bad), Goes::Stopped => self.sign(Sign::No, 14.0, t.dim) };
        let time = if runs { crate::say::clock(((crate::talk::now() as i64 - j.since).max(0) / 1000) as u64) } else { String::new() };
        let end = if hot && runs { self.button(Sign::Close, 26.0, l.r6, 13.0, &stop, tr("停止"), Do::Halt(j.id.clone())) } else { row().h(26.0).center_y().child(self.small(time, t.dim)) };
        // What it does, or how it ended, and what that was.
        let one = |s: &str| s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().to_owned();
        let about = if j.agent { [j.said.clone(), if j.tokens > 0 { crate::say::count(j.tokens) } else { String::new() }].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(crate::say::SEP) } else if runs { one(&j.command) } else { j.said.clone() };
        let title = if j.title.trim().is_empty() { one(&j.command) } else { one(&j.title) };
        let inner = 10.0 + deep as f32 * 18.0;
        let line = text(about, l.t4, if j.goes == Goes::Failed { t.bad } else { t.dim }).cut(Cut::End);
        let e = col().key(&*key).label(&*title).w_full().pl(inner).pr(6.0).py(5.0).radius(l.r10).hover(if on { [0; 4] } else { t.over }).on_press(if j.agent { Do::Into(j.id.clone()) } else { Do::Peek(j.id.clone()) })
            .child(row().w_full().h(26.0).gap(10.0).center_y().child(row().w(15.0).center().child(sign)).child(self.t(title, t.ink).grow(1.0)).child(end))
            .child(row().w_full().pl(25.0).pb(2.0).child(if j.agent || !runs { line } else { line.mono() }));
        let mut e = col().w_full().pb(1.0).child(e);
        if self.panel.open.as_ref() == Some(&j.id) { e = e.child(self.output(s, j, w - 16.0 - inner)); }
        e
    }
    /// All of a command, and the end of what it wrote.
    fn output(&self, s: &Session, j: &Job, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let out = s.outs.get(&j.id);
        let all = out.map(|o| told(&o.text)).unwrap_or_default();
        let lines: Vec<&str> = all.trim_end().lines().collect();
        let most = self.look.n.tail as usize;
        let line = |s: &str, c| text(if s.is_empty() { " " } else { s }, l.t4, c).mono().cut(Cut::End).line(l.t4 * 1.5);
        let command: Vec<&str> = j.command.trim().lines().collect();
        let mut e = col().w((w - 4.0).max(60.0)).px(10.0).py(8.0).radius(l.r10).fill(t.code);
        for c in command.iter().take(6) { e = e.child(line(c, t.ink)); }
        if command.len() > 6 { e = e.child(self.small(tr!("省略 {} 行", command.len() - 6), t.faint)); }
        e = e.child(el::el().h(6.0));
        let more = lines.len() > most || out.is_some_and(|o| o.cut);
        match out {
            Some(o) if lines.is_empty() && !o.note.is_empty() => e = e.child(self.small(o.note.as_str(), t.dim)),
            _ => for s in &lines[lines.len().saturating_sub(most)..] { e = e.child(line(s, t.dim)); }
        }
        if !lines.is_empty() {
            let b = |s: &str, sign: Sign, key: &str, act: Do| row().key(format!("{key}-{}", j.id)).label(s).h(24.0).px(6.0).gap(5.0).radius(l.r6).center_y().hover(t.over).on_press(act).child(self.sign(sign, 13.0, t.dim)).child(self.small(s, t.dim));
            e = e.child(row().w_full().pt(4.0).gap(2.0).children(more.then(|| b(tr("看全部输出"), Sign::File, "whole", Do::Whole(j.id.clone())))).child(b(tr("复制输出"), Sign::Copy, "take", Do::Take(j.id.clone()))));
        }
        row().w_full().pl(10.0).pb(6.0).child(e)
    }
}
/// What a terminal would show of it: without colours, and only what a line that was written over held at last.
pub fn told(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        if x != '\u{1b}' { out.push(x); continue; }
        match c.next() {
            Some('[') => { while c.next().is_some_and(|x| !('@'..='~').contains(&x)) {} }
            Some(']') => { while let Some(x) = c.next() { if x == '\u{7}' { break; } if x == '\u{1b}' { c.next(); break; } } }
            Some('(' | ')') => { c.next(); }
            _ => {}
        }
    }
    clean(&out.split('\n').map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or_default()).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn job(id: &str, agent: bool, goes: Goes, parent: Option<&str>) -> Job { Job { id: id.into(), agent, title: id.into(), command: String::new(), goes, said: String::new(), since: 0, parent: parent.map(str::to_owned), session: String::new(), talks: false, works: false, tokens: 0 } }
    #[test]
    fn what_runs_comes_first() {
        let v = [job("j1", false, Goes::Done, None), job("j2", true, Goes::Runs, None), job("j2.1", false, Goes::Done, Some("j2")), job("j3", false, Goes::Failed, None), job("j4", false, Goes::Runs, None), job("j5", false, Goes::Runs, Some("j9"))];
        let ids = |all| { let (v, n) = order(&v, all); (v.iter().map(|(d, j)| format!("{d}{}", j.id)).collect::<Vec<_>>().join(" "), n) };
        assert_eq!(ids(false), ("0j2 1j2.1 0j4 0j5 0j3".into(), 1));
        assert_eq!(ids(true), ("0j2 1j2.1 0j4 0j5 0j3 0j1".into(), 0));
        // One that's its own parent isn't there forever.
        assert_eq!(order(&[job("a", true, Goes::Runs, Some("b")), job("b", true, Goes::Runs, Some("a"))], true).0.len(), 0);
    }
    #[test]
    fn output_is_read_like_in_a_terminal() { assert_eq!(told("\u{1b}[1;31m错\u{1b}[0m\r\n 1%\r 50%\r100%\n\u{1b}]0;x\u{7}好\u{1b}(B"), "错\n100%\n好"); }
}
