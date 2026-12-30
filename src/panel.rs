//! What's at the right: what goes on in the background, and a file that's looked at. Where there's no room beside the conversation, it lies over it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use qingqi::el::{self, Cut, col, row, text};
use qingqi::scroll::Scroll;

use crate::app::{App, Do, LEAST};
use crate::bend::{Bend, mark};
use crate::changes::Bench;
use crate::desk::{Goes, Job, Session};
use crate::flow::Flow;
use crate::keep::short;
use crate::paths::among;
use crate::signs::Sign;
use crate::talk::{From, Part, Turn, clean};
use crate::turns::Made;
use crate::view::{El, HEAD};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Tasks, /** The repository: what isn't committed, and what was. */ Git, File, /** What's in the context. */ Context }
/// All there are, in their order, with a key, a sign, what they're called and what's said about them.
const TABS: [(Tab, &str, Sign, &str, &str); 4] = [
    (Tab::Tasks, "tab-tasks", Sign::Shell, "后台", "后台命令和子代理"),
    (Tab::Git, "tab-git", Sign::Branch, "git", "git：更改和历史"),
    (Tab::File, "tab-file", Sign::Eye, "查看", "查看打开的文件和差异"),
    (Tab::Context, "tab-ctx", Sign::Stack, "上下文", "上下文里有什么"),
];

/// A file that's looked at, or something else that's read like one.
pub struct Leaf { pub name: String, /** Where it is, if it's a file. */ pub file: Option<PathBuf>, pub holds: Holds, /** The turn that has changed it, and which of its files it is, or all of them. */ pub of: Option<(Arc<Made>, Option<usize>)>, /** That's how it has changed. */ pub differs: bool, /** Where it was opened from. */ pub back: Option<Tab> }
pub enum Holds { Text(Vec<Turn>), Picture }
pub struct Panel {
    pub tab: Tab, /** The command whose output is shown, and whether all those that are over are. */ pub open: Option<String>, pub all: bool,
    pub scroll: Scroll, /** It lies over the rest. */ pub over: bool, /** How far it's out, beside the conversation and over it. */ pub slide: Bend, pub drawer: Bend,
    pub leaf: Option<Leaf>, pub flow: Flow, /** What the page about the repository has of its own. */ pub bench: Bench,
}
impl Panel {
    pub fn new(out: bool) -> Self { Panel { tab: Tab::Tasks, open: None, all: false, scroll: Scroll::default(), over: false, slide: Bend::new(out as u8 as f32, 0.24), drawer: Bend::new(0.0, 0.26), leaf: None, flow: Flow::default(), bench: Bench::default() } }
    /// What a command wrote is shown from its end, and everything else from its beginning.
    pub fn look(&mut self, l: Leaf) { self.flow = if l.differs || l.file.is_some() { Flow::read() } else { Flow::default() }; (self.tab, self.leaf) = (Tab::File, Some(l)); }
    /// What was read is let go of.
    pub fn shut(&mut self) { let to = self.leaf.take().and_then(|l| l.back).unwrap_or(Tab::Tasks); if self.tab == Tab::File { self.tab = to; } self.flow = Flow::default(); }
}

/// How wide a short text is, about: letters that fill a square, and others.
pub fn about(s: &str, size: f32) -> f32 { s.chars().map(|c| if c.is_ascii() { size * 0.58 } else { size }).sum() }

/// How much of a file is read, and how many of its lines are shown.
const READS: usize = 512 << 10;
const LINES: usize = 4000;
const PICTURES: &str = " png jpg jpeg webp gif svg bmp avif ico tiff ";
/// Those that say nothing here, or not all there is to them.
const OUTSIDE: &str = " html htm xhtml pdf doc docx xls xlsx ppt pptx odt ods odp epub mp4 webm mkv mov avi mp3 wav ogg flac m4a opus zip gz xz zst tar 7z rar deb rpm iso ttf otf woff woff2 sqlite db desktop ";

/// There's nothing of it to be read here.
pub fn is_other(p: &Path) -> bool { among(p, OUTSIDE) || among(p, PICTURES) }
/// What can be done with a file here.
pub enum Read { Text(String), Picture, /** It's for another program. */ Outside }
pub fn read(p: &Path) -> Read {
    use std::io::Read as _;
    if !p.is_file() || among(p, OUTSIDE) { return Read::Outside; }
    if among(p, PICTURES) { return Read::Picture; }
    let mut b = vec![];
    if std::fs::File::open(p).and_then(|f| f.take(READS as u64 + 1).read_to_end(&mut b)).is_err() { return Read::Outside; }
    let long = b.len() > READS;
    b.truncate(READS);
    // Half of a letter may be at the end.
    let s = match std::str::from_utf8(&b) { Ok(s) => s, Err(e) if long && e.error_len().is_none() => std::str::from_utf8(&b[..e.valid_up_to()]).unwrap(), Err(_) => return Read::Outside };
    if s.contains('\0') { return Read::Outside; }
    Read::Text(if among(p, " md markdown ") && !long { s.into() } else { fenced(s, &p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()), long) })
}
/// As a block of code, with the beginning of it only if there's too much.
pub fn fenced(s: &str, of: &str, long: bool) -> String {
    let mut most = 2;
    let mut run = 0;
    for c in s.chars() { if c == '`' { run += 1; most = most.max(run); } else { run = 0; } }
    let fence = "`".repeat(most + 1);
    let end = s.match_indices('\n').nth(LINES - 1).map_or(s.len(), |i| i.0);
    let cut = long || end < s.len();
    format!("{}{fence}{of}\n{}\n{fence}\n", if cut { format!("> 文件太长，只显示前 {} 行。\n\n", s[..end].lines().count()) } else { String::new() }, s[..end].trim_end_matches('\n'))
}
pub fn page(s: String) -> Holds { let mut t = Turn::new(From::Nobody); t.parts.push(Part::Say(s)); Holds::Text(vec![t]) }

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
        let all = TABS.iter().map(|t| one(t.3, &count(t.0))).sum::<f32>() <= w - 12.0 - 8.0 - l.h38;
        let round = (l.r10 - 2.0).max(0.0);
        let tabs = row().child(mark("tabs", TABS.iter().find(|t| t.0 == n.tab).map(|t| t.1), round, t.pick)).children(TABS.iter().map(|(of, key, sign, word, hint)| {
            let (on, n) = (n.tab == *of, count(*of));
            let ink = if on { t.ink } else { t.dim };
            row().key(*key).label(*word).hint(*hint).h(l.h32).px(7.0).center_y().radius(round).hover(t.over).on_press(Do::Tab(*of)).child(self.sign(*sign, 16.0, ink)).children((all || on).then(|| row().pl(6.0).child(self.t(*word, ink)))).children(n.map(|n| row().pl(5.0).child(self.small(n, if on { t.dim } else { t.faint }))))
        }));
        let head = row().w_full().h(HEAD).pl(12.0).pr(8.0).center_y().child(tabs).child(el::el().grow(1.0)).child(self.button(Sign::Aside, l.h38, l.r12, 17.0, "panel-shut", "收起右栏（Ctrl+Shift+B）", Do::Panel));
        let e = col().w(w).h(h).key("panel").on_press(Do::Nothing).child(head);
        match n.tab { Tab::Git => e.child(self.changes(w, h - HEAD)), Tab::Tasks => e.child(self.tasks(w)), Tab::Context => e.child(self.context(w)), Tab::File if n.leaf.is_none() => e.child(self.nothing("还没有打开文件\n点文件名或者 git 里的一行在这里看", None)), Tab::File => self.leaf(e, w, h) }
    }
    fn tasks(&self, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Some(s) = self.desk.root() else { return col() };
        let (v, left) = order(&s.tasks, self.panel.all);
        if v.is_empty() { return self.nothing("没有后台任务\n后台命令和子代理会显示在这里", None); }
        let mut e = col().w_full().grow(1.0).key("tasks").px(8.0).pb(14.0).scroll(self.panel.scroll.at);
        // Whose they are, once there's more than one to talk to.
        let now = self.desk.now.as_deref();
        if v.iter().any(|(_, j)| j.agent) {
            let on = now == Some(&s.id);
            let agent = s.tasks.iter().find(|j| self.desk.current().and_then(|c| c.agent.as_ref()).is_some_and(|a| a.1 == j.id)).map(|j| format!("job-{}", j.id));
            e = e.child(mark("agents", Some(if on { "job-main" } else { agent.as_deref().unwrap_or("") }), l.r10, t.pick));
            e = e.child(col().w_full().pb(1.0).child(row().key("job-main").label("主会话").w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(if on { [0; 4] } else { t.over }).on_press(Do::Into(String::new())).child(self.sign(Sign::Chats, 15.0, t.dim)).child(self.t("主会话", t.ink).grow(1.0))));
        }
        for (deep, j) in v { e = e.child(self.job(s, j, deep, w)); }
        if left > 0 { e = e.child(row().key("jobs-all").label("展开").w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Ended).child(self.sign(Sign::Right, 12.0, t.faint)).child(self.small(format!("展开 {left} 个已结束的命令"), t.dim))); }
        if s.lost_tasks > 0 { e = e.child(row().w_full().h(30.0).px(10.0).center_y().child(self.small(format!("更早的 {} 个没有列出", s.lost_tasks), t.faint))); }
        e
    }
    fn job(&self, s: &Session, j: &Job, deep: usize, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (key, stop) = (format!("job-{}", j.id), format!("stop-{}", j.id));
        let runs = j.goes == Goes::Runs;
        let hot = self.hot == key || self.hot == stop;
        let on = j.agent && self.desk.current().and_then(|c| c.agent.as_ref()).is_some_and(|a| a.1 == j.id);
        let sign = match j.goes { Goes::Runs if !j.agent || j.works => self.spin(15.0), Goes::Runs => self.sign(Sign::Clock, 15.0, t.dim), Goes::Done => self.sign(Sign::Tick, 15.0, t.ok), Goes::Failed => self.sign(Sign::Close, 14.0, t.bad), Goes::Stopped => self.sign(Sign::No, 14.0, t.dim) };
        let time = if runs { crate::say::clock(((crate::talk::now() as i64 - j.since).max(0) / 1000) as u64) } else { String::new() };
        let end = if hot && runs { self.button(Sign::Close, 26.0, l.r6, 13.0, &stop, "停止", Do::Halt(j.id.clone())) } else { row().h(26.0).center_y().child(self.small(time, t.dim)) };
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
        if command.len() > 6 { e = e.child(self.small(format!("省略 {} 行", command.len() - 6), t.faint)); }
        e = e.child(el::el().h(6.0));
        let more = lines.len() > most || out.is_some_and(|o| o.cut);
        match out {
            Some(o) if lines.is_empty() && !o.note.is_empty() => e = e.child(self.small(o.note.as_str(), t.dim)),
            _ => for s in &lines[lines.len().saturating_sub(most)..] { e = e.child(line(s, t.dim)); }
        }
        if !lines.is_empty() {
            let b = |s: &str, sign: Sign, key: &str, act: Do| row().key(format!("{key}-{}", j.id)).label(s).h(24.0).px(6.0).gap(5.0).radius(l.r6).center_y().hover(t.over).on_press(act).child(self.sign(sign, 13.0, t.dim)).child(self.small(s, t.dim));
            e = e.child(row().w_full().pt(4.0).gap(2.0).children(more.then(|| b("看全部输出", Sign::File, "whole", Do::Whole(j.id.clone())))).child(b("复制输出", Sign::Copy, "take", Do::Take(j.id.clone()))));
        }
        row().w_full().pl(10.0).pb(6.0).child(e)
    }
    fn leaf(&self, e: El, w: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Some(f) = &self.panel.leaf else { return e };
        let dir = f.file.as_ref().and_then(|p| p.parent()).map(|d| short(&d.to_string_lossy())).unwrap_or_default();
        let b = |s: Sign, key: &str, hint: &str, act: Do| self.button(s, 30.0, l.r6, 15.0, key, hint, act);
        let bar = row().w_full().h(46.0).pl(if f.back.is_some() { 8.0 } else { 18.0 }).pr(8.0).gap(2.0).center_y().children(f.back.map(|_| b(Sign::Left, "leaf-back", "返回", Do::Shut)))
            .child(col().grow(1.0).child(text(f.name.as_str(), l.t3, t.ink).bold().cut(Cut::Middle)).children((!dir.is_empty()).then(|| text(dir, l.t4, t.dim).cut(Cut::Path))))
            .children(f.file.as_ref().map(|p| b(Sign::Out, "leaf-out", "用默认程序打开", Do::Outside(p.clone()))))
            .children(f.file.as_ref().and_then(|p| p.parent()).map(|d| b(Sign::Dir, "leaf-dir", "打开所在目录", Do::Outside(d.into()))))
            .children(f.back.is_none().then(|| b(Sign::Close, "leaf-shut", "关闭", Do::Shut)));
        // Both ways to look at it, if there's something to be seen in each.
        let both = f.of.as_ref().and_then(|(m, n)| m.items.get((*n)?)).is_some_and(|i| i.size.is_some() && !among(&i.path, OUTSIDE) && i.change.as_ref().is_some_and(|c| c.lines.is_some_and(|l| l != (0, 0))));
        let way = |on: bool, key: &str, s: &str| row().key(key).label(s).h(l.h32 - 4.0).px(12.0).center_y().radius((l.r10 - 2.0).max(0.0)).hover(if on { [0; 4] } else { t.over }).on_press(if on { Do::Nothing } else { Do::Flip }).child(self.small(s, if on { t.ink } else { t.dim }));
        let e = e.child(bar).children(both.then(|| row().w_full().px(16.0).pb(10.0).child(row().padding(2.0).radius(l.r10).fill(t.soft).child(mark("ways", Some(if f.differs { "way-diff" } else { "way-file" }), (l.r10 - 2.0).max(0.0), t.pick)).child(way(f.differs, "way-diff", "差异")).child(way(!f.differs, "way-file", "内容")))));
        match &f.holds {
            Holds::Text(_) => e.child(el::el().key("leaf").w_full().grow(1.0)),
            Holds::Picture => {
                let p = f.file.as_deref().unwrap_or(Path::new(""));
                e.child(col().w_full().grow(1.0).center().child(match self.pics.of(p) {
                    Some(o) => { let (pw, ph) = o.fit((w - 32.0) * self.k, (h - HEAD - 46.0 - 32.0).max(40.0) * self.k); self.shot(&o, pw, ph, l.r10).key("leaf-pic").label("查看大图").hint("查看大图").on_press(Do::Show(p.into())) }
                    None => self.t("这个文件已经不在了", t.dim),
                }))
            }
        }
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
/// The name of a file.
pub fn name(p: &Path) -> String { p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()) }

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
    #[test]
    fn files_are_read_or_left_to_others() {
        let d = std::env::temp_dir().join(format!("lmd-leaf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let of = |n: &str, b: &[u8]| { std::fs::write(d.join(n), b).unwrap(); match read(&d.join(n)) { Read::Text(s) => s, Read::Picture => "图".into(), Read::Outside => "外".into() } };
        assert_eq!(of("a.md", "# 好\n".as_bytes()), "# 好\n");
        assert_eq!(of("a.rs", b"let a = `x```;\n"), "````rs\nlet a = `x```;\n````\n");
        assert_eq!([of("a.html", b"<p>"), of("a.png", b"x"), of("a.bin", b"a\0b"), of("b.txt", b"\xff\xfe")], ["外", "图", "外", "外"]);
        assert!(matches!(read(&d), Read::Outside) && matches!(read(&d.join("none")), Read::Outside));
        let long = "好\n".repeat(5000);
        let s = of("long.txt", long.as_bytes());
        assert!(s.starts_with("> 文件太长，只显示前 4000 行。") && s.lines().count() < 4010);
        let s = of("wide.txt", "好".repeat(READS).as_bytes());
        assert!(s.starts_with("> 文件太长") && s.len() < READS + 200);
        std::fs::remove_dir_all(d).unwrap();
    }
}
