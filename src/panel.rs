//! What's at the right: what goes on in the background, the repository, what's in the context, and what's looked at. Where there's no room beside the conversation, it lies over it.

use std::collections::BTreeSet;

use qingqi::el::{self, Cut, col, row, text};
use qingqi::scroll::Scroll;

use crate::app::{App, Do, LEAST};
use crate::bend::{Bend, mark};
use crate::changes::Bench;
use crate::desk::{Job, Session};
use crate::flow::Flow;
use crate::leaf::{Go, Leaf, Past};
use crate::signs::Sign;
use crate::talk::clean;
use crate::view::{El, HEAD};
use crate::words::{tr, zh};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Tasks, /** The repository: what isn't committed, and what was. */ Git, File, /** What's in the context. */ Context, /** The browser. */ Web }
/// All there are, in their order, with a key, a sign, what they're called and what's said about them.
const TABS: [(Tab, &str, Sign, &str, &str); 5] = [
    (Tab::Tasks, "tab-tasks", Sign::Shell, zh!("后台"), zh!("后台命令和子代理")),
    (Tab::Git, "tab-git", Sign::Git, zh!("Git"), zh!("Git：更改和历史")),
    (Tab::File, "tab-file", Sign::Eye, zh!("查看"), zh!("查看打开的文件和 Diff")),
    (Tab::Context, "tab-ctx", Sign::Stack, zh!("上下文"), zh!("上下文里有什么")),
    (Tab::Web, "tab-web", Sign::Web, zh!("浏览器"), zh!("浏览器，AI 也能操作")),
];

pub struct Panel {
    pub tab: Tab, /** The command whose output is shown. */ pub open: Option<String>, /** The rows of the tree that are folded or open, other than they'd be by themselves, and the one the keys go from. */ pub flip: BTreeSet<String>, pub at: Option<String>,
    pub scroll: Scroll, /** It lies over the rest. */ pub over: bool, /** How far it's out, beside the conversation and over it. */ pub slide: Bend, pub drawer: Bend,
    /** What's looked at, what was before it and after it, with how far that was scrolled, and the page one came from to all that. */ pub leaf: Option<Leaf>, pub was: Vec<(Go, f32)>, pub next: Vec<(Go, f32)>, pub from: Option<Tab>, pub flow: Flow,
    /** What a session has changed, what that was read for, and what's to be said of turns that nothing is known of. */ pub past: Option<((String, usize), Option<Past>, String)>,
    /** What the page about the repository has of its own. */ pub bench: Bench,
}
impl Panel {
    pub fn new(out: bool) -> Self { Panel { tab: Tab::Tasks, open: None, flip: BTreeSet::new(), at: None, scroll: Scroll::default(), over: false, slide: Bend::new(out as u8 as f32, 0.24), drawer: Bend::new(0.0, 0.26), leaf: None, was: vec![], next: vec![], from: None, flow: Flow::default(), past: None, bench: Bench::default() } }
}

/// How wide a short text is, about: letters that fill a square, and others.
pub fn about(s: &str, size: f32) -> f32 { s.chars().map(|c| if c.is_ascii() { size * 0.58 } else { size }).sum() }

impl App {
    /// How wide it is beside the conversation.
    pub fn panel_wide(&self) -> f32 { self.keep.wide.1.map_or(self.look.n.panel, f32::from).max(LEAST.1).min(if self.fits() { self.spare() } else { (self.size().0 - 48.0).max(200.0) }).round() }
    /// `over` is how far it is from the edges of the window: what's in it is as far down as it would be without that.
    pub fn panel(&self, w: f32, h: f32, over: f32) -> El {
        let (l, t, n) = (&self.look, &self.tone, &self.panel);
        // How many there are is said where that's of use.
        let count = |of: Tab| (of == Tab::Tasks).then(|| self.desk.root().map_or(0, |s| s.at_work() as usize)).filter(|n| *n > 0).map(|n| if n > 999 { "999+".into() } else { n.to_string() });
        let one = |word: &str, n: &Option<String>| 14.0 + 16.0 + if word.is_empty() { 0.0 } else { 6.0 + about(word, l.t3) } + n.as_ref().map_or(0.0, |n| 5.0 + about(n, l.t4));
        // Where there isn't room for all of the words, only the one that's shown keeps its own.
        let tabs = || TABS.iter().filter(|t| t.0 != Tab::Web || self.web.is_there());
        let all = tabs().map(|t| one(tr(t.3), &count(t.0))).sum::<f32>() <= w - 12.0 - 8.0 - l.h38;
        let round = (l.r10 - 2.0).max(0.0);
        let tabs = row().child(mark("tabs", tabs().find(|t| t.0 == n.tab).map(|t| t.1), round, t.pick)).children(tabs().map(|(of, key, sign, word, hint)| {
            let changed = if *of == Tab::Git { self.git.repo().map_or(0, |r| r.staged.iter().chain(&r.torn).chain(&r.files).map(|f| &f.path).collect::<BTreeSet<_>>().len()) } else { 0 };
            let (word, hint) = (tr(word), if changed > 0 { tr!("Git：{} 个文件有改动", changed) } else { tr(hint).into() });
            let (on, n) = (n.tab == *of, count(*of));
            let ink = if on { t.ink } else { t.dim };
            row().key(*key).label(word).hint(hint).h(l.h32).px(7.0).center_y().radius(round).hover(t.over).on_press(Do::Tab(*of)).child(self.sign(*sign, 16.0, ink)).children((all || on).then(|| row().pl(6.0).child(self.t(word, ink)))).children(n.map(|n| row().pl(5.0).child(self.small(n, if on { t.dim } else { t.faint }))))
        }));
        let head = row().w_full().h(HEAD - 2.0 * over).pl(12.0).pr(8.0).center_y().child(tabs).child(el::el().grow(1.0)).child(self.button(Sign::Aside, l.h38, l.r12, 17.0, "panel-shut", tr("收起右栏（Ctrl+Shift+B）"), Do::Panel));
        let e = col().w(w).h(h).key("panel").on_press(Do::Nothing).child(head).child(el::el().h(over));
        let h = h + over;
        match n.tab { Tab::Git => e.child(self.changes(w, h - HEAD)), Tab::Tasks => e.child(self.tasks(w)), Tab::Context => e.child(self.context(w)), Tab::File => self.leaf(e, w, h), Tab::Web => e.child(self.web_page(w)) }
    }
    /// All of a command, and the end of what it wrote.
    pub fn output(&self, s: &Session, j: &Job, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let out = s.outs.get(&j.id);
        let all = out.map(|o| told(&o.text)).unwrap_or_default();
        let lines: Vec<&str> = all.trim_end().lines().collect();
        let most = self.look.n.tail as usize;
        let line = |s: &str, c| text(if s.is_empty() { " " } else { s }, l.t4, c).mono().cut(Cut::End).line(l.t4 * 1.5);
        let command: Vec<&str> = j.command.trim().lines().collect();
        // The buttons stand in line with what's written, and their ground reaches out to the left.
        let mut top = col().w_full().px(6.0);
        for c in command.iter().take(6) { top = top.child(line(c, t.ink)); }
        if command.len() > 6 { top = top.child(self.small(tr!("省略 {} 行", command.len() - 6), t.faint)); }
        top = top.child(el::el().h(6.0));
        let more = lines.len() > most || out.is_some_and(|o| o.cut);
        match out {
            Some(o) if lines.is_empty() && !o.note.is_empty() => top = top.child(self.small(o.note.as_str(), t.dim)),
            _ => for s in &lines[lines.len().saturating_sub(most)..] { top = top.child(line(s, t.dim)); }
        }
        let mut e = col().w(w.max(60.0)).px(4.0).py(8.0).radius(l.r10).fill(t.code).child(top);
        if !lines.is_empty() {
            let b = |s: &str, sign: Sign, key: &str, act: Do| row().key(format!("{key}-{}", j.id)).label(s).h(24.0).px(6.0).gap(5.0).radius(l.r6).center_y().hover(t.over).on_press(act).child(self.sign(sign, 13.0, t.dim)).child(self.small(s, t.dim));
            e = e.child(row().w_full().pt(4.0).gap(2.0).children(more.then(|| b(tr("看全部输出"), Sign::File, "whole", Do::Whole(j.id.clone())))).child(b(tr("复制输出"), Sign::Copy, "take", Do::Take(j.id.clone()))));
        }
        e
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
    #[test]
    fn output_is_read_like_in_a_terminal() { assert_eq!(told("\u{1b}[1;31m错\u{1b}[0m\r\n 1%\r 50%\r100%\n\u{1b}]0;x\u{7}好\u{1b}(B"), "错\n100%\n好"); }
}
