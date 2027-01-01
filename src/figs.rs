//! Formulas and diagrams. A program of its own turns them into pictures: it's started once there's one to draw, and ended when no other
//! has come for a while, so that nothing of it is there otherwise. What has been drawn is kept in a file, and isn't drawn again.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use qingqi::el::Color;
use qingqi::window::Waker;
use serde_json::{Value, json};

use crate::pics::{Shot, folder};
use crate::words::zh;

/// Changes with how they're drawn, so that earlier ones aren't taken for new.
const HOW: u32 = 1;
/// How long the program stays after the last one, and how long one may take.
const STAYS: Duration = Duration::from_secs(8);
const MOST: i32 = 8000;
/// Longer ones aren't drawn.
const LONG: usize = 60_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind { Inline, Math, Diagram }
/// One that's drawn: formulas are measured in the size of their letters, and diagrams in points. `down` is what's below the line.
#[derive(Clone, PartialEq, Debug)]
pub struct Fig { pub shot: Rc<Shot>, pub w: f32, pub h: f32, pub down: f32 }
#[derive(Clone)]
pub enum Now { Waits, Here(Rc<Fig>), Bad(Rc<str>) }
struct Ask { id: u64, to: PathBuf, line: String }
type News = Arc<Mutex<Vec<(u64, Result<[f32; 3], String>)>>>;
/// The colours they're drawn in, over what's behind them.
#[derive(Clone, Copy, PartialEq, Hash)]
pub struct Ink { pub ink: Color, pub view: Color, pub accent: Color }

pub struct Figs { kept: RefCell<HashMap<u64, Now>>, to: RefCell<Option<Sender<Ask>>>, news: News, waker: Option<Waker>, /** What the user has unfolded, or wants to see the source of. */ open: RefCell<HashSet<u64>>, /** Another one each time that anything of it has changed. */ stamp: std::cell::Cell<u64> }
fn file(id: u64) -> PathBuf { folder().join(format!("fig-{id:016x}.svg")) }
pub fn is_one(p: &Path) -> bool { p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("fig-")) && p.parent() == Some(&folder()) }
/// How large one that's in a file already is.
fn read(p: &Path) -> Option<[f32; 3]> {
    let mut f = std::fs::File::open(p).ok()?;
    f.seek(SeekFrom::End(-64)).ok()?;
    let mut s = String::new();
    f.take(64).read_to_string(&mut s).ok()?;
    let v: Vec<f32> = s.rsplit_once("<!--")?.1.strip_suffix("-->")?.split(' ').filter_map(|v| v.parse().ok()).collect();
    <[f32; 3]>::try_from(v).ok()
}
impl Figs {
    pub fn new(waker: Option<Waker>) -> Self { Figs { kept: Default::default(), to: RefCell::new(None), news: Default::default(), waker, open: Default::default(), stamp: Default::default() } }
    pub fn stamp(&self) -> u64 { self.stamp.get() }
    /// What there is of one by now. It's asked for if there's nothing.
    pub fn get(&self, kind: Kind, text: &str, c: Ink) -> Now {
        let id = { let mut h = DefaultHasher::new(); (HOW, kind, text, c).hash(&mut h); h.finish() };
        if let Some(n) = self.kept.borrow().get(&id) { return n.clone(); }
        let to = file(id);
        let n = if text.len() > LONG { Now::Bad(zh!("内容过长").into()) } else if let Some(v) = read(&to) { std::fs::File::open(&to).and_then(|f| f.set_modified(std::time::SystemTime::now())).ok(); here(id, v) } else { Now::Waits };
        self.kept.borrow_mut().insert(id, n.clone());
        if matches!(n, Now::Waits) && let Some(w) = &self.waker {
            let hex = |c: Color| format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2]);
            let kind = match kind { Kind::Inline => "inline", Kind::Math => "math", Kind::Diagram => "mermaid" };
            let line = json!({ "kind": kind, "text": text, "to": to, "font": "sans-serif", "ink": hex(c.ink), "view": hex(c.view), "accent": hex(c.accent) }).to_string();
            let (news, w) = (self.news.clone(), w.clone());
            self.to.borrow_mut().get_or_insert_with(|| { let (a, b) = channel(); std::thread::spawn(move || work(&b, &news, &w)); a }).send(Ask { id, to, line }).ok();
        }
        n
    }
    /// Takes in what has been drawn. True if there was something.
    pub fn take(&self) -> bool {
        let v = std::mem::take(&mut *self.news.lock().unwrap());
        let mut kept = self.kept.borrow_mut();
        for (id, r) in &v { kept.insert(*id, match r { Ok(v) => here(*id, *v), Err(e) => Now::Bad(e.as_str().into()) }); }
        if !v.is_empty() { self.stamp.set(self.stamp.get() + 1); }
        !v.is_empty()
    }
    pub fn is_open(&self, id: u64) -> bool { self.open.borrow().contains(&id) }
    pub fn turn(&self, id: u64) { self.stamp.set(self.stamp.get() + 1); let mut o = self.open.borrow_mut(); if !o.remove(&id) { o.insert(id); } }
    /// Forgets those of other sessions: they're in their files.
    pub fn rest(&self) { self.kept.borrow_mut().retain(|_, n| !matches!(n, Now::Here(_))); }
}
fn here(id: u64, [w, h, down]: [f32; 3]) -> Now { Now::Here(Rc::new(Fig { shot: Rc::new(Shot { id, file: file(id), w: (w.ceil() as u32).max(1), h: (h.ceil() as u32).max(1), any: true }), w, h, down })) }

/// Beside the program itself, or where a package puts it.
pub fn helper(name: &str) -> Option<PathBuf> { beside(&std::env::current_exe().ok()?, name) }
/// An AppImage is somewhere else each time, so what's next to the program comes before the fixed place.
fn beside(own: &Path, name: &str) -> Option<PathBuf> {
    let (near, lib) = (own.with_file_name(format!("mi-agent-desktop-{name}")), format!("lib/mi-agent-desktop/{name}"));
    [near, own.parent()?.parent()?.join(&lib), Path::new("/usr").join(&lib)].into_iter().find(|p| p.is_file())
}
/// What `figures` says of what it can't draw. It only speaks Chinese, and that's said in the window's language where it's shown.
#[cfg(test)]
pub const THEIRS: [&str; 3] = [zh!("公式过大"), zh!("公式为空"), zh!("不支持的图表类型")];
struct Helper { child: Child, out: BufReader<ChildStdout> }
impl Helper {
    fn start() -> Option<Helper> {
        let mut child = Command::new(helper("figures")?).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).current_dir("/").spawn().ok()?;
        let out = BufReader::new(child.stdout.take()?);
        Some(Helper { child, out })
    }
    fn ask(&mut self, line: &str) -> Result<Value, String> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{line}").map_err(|_| zh!("绘图程序意外退出"))?;
        let mut p = libc::pollfd { fd: self.out.get_ref().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut p, 1, MOST) } <= 0 { return Err(zh!("绘制超时，已停止").into()); }
        let mut s = String::new();
        self.out.read_line(&mut s).ok();
        serde_json::from_str(&s).map_err(|_| zh!("图表过大或过于复杂").into())
    }
}
impl Drop for Helper { fn drop(&mut self) { self.child.kill().ok(); self.child.wait().ok(); } }
fn work(rx: &Receiver<Ask>, news: &News, waker: &Waker) {
    let mut helper: Option<Helper> = None;
    loop {
        let a = if helper.is_some() { match rx.recv_timeout(STAYS) { Ok(a) => a, Err(RecvTimeoutError::Timeout) => { helper = None; continue; } Err(_) => return } } else { let Ok(a) = rx.recv() else { return }; a };
        if helper.is_none() {
            use std::os::unix::fs::DirBuilderExt;
            std::fs::DirBuilder::new().recursive(true).mode(0o700).create(folder()).ok();
            helper = Helper::start();
        }
        let r = match &mut helper {
            None => Err(zh!("未找到绘图程序 mi-agent-desktop-figures").into()),
            Some(h) => h.ask(&a.line),
        };
        let r = match r {
            Err(e) => { helper = None; Err(e) }
            Ok(v) => if let Some(e) = v["error"].as_str() { Err(e.lines().next().unwrap_or_default().chars().take(300).collect()) } else {
                let n = [&v["w"], &v["h"], &v["down"]].map(|v| v.as_f64().unwrap_or(0.0) as f32);
                // So that it needn't be measured again.
                std::fs::OpenOptions::new().append(true).open(&a.to).and_then(|mut f| write!(f, "\n<!--{} {} {}-->", n[0], n[1], n[2])).map(|()| n).map_err(|e| e.to_string())
            }
        };
        news.lock().unwrap().push((a.id, r));
        waker.wake();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers_are_found_wherever_all_of_it_is() {
        let d = std::env::temp_dir().join(format!("lm-beside-{}", std::process::id()));
        let (bin, lib) = (d.join("usr/bin"), d.join("usr/lib/mi-agent-desktop"));
        for p in [&bin, &lib] { std::fs::create_dir_all(p).unwrap(); }
        let own = bin.join("mi-agent-desktop");
        for n in ["figures", "web"] {
            std::fs::write(lib.join(n), "").unwrap();
            assert_eq!(beside(&own, n), Some(lib.join(n)));
            // One built beside the program comes first.
            let near = bin.join(format!("mi-agent-desktop-{n}"));
            std::fs::write(&near, "").unwrap();
            assert_eq!(beside(&own, n), Some(near));
        }
        std::fs::remove_dir_all(&d).ok();
    }
    #[test]
    fn what_figures_says_is_known() { let s = include_str!("../figures/src/main.rs"); for t in super::THEIRS { assert!(s.contains(&format!("\"{t}\"")), "{t}"); } }
    #[test]
    fn what_is_drawn_is_found_again() {
        let p = std::env::temp_dir().join(format!("lmd-fig-{}.svg", std::process::id()));
        std::fs::write(&p, "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='50' viewBox='0 0 1 1'></svg>\n<!--3.5 1.25 0.4-->").unwrap();
        assert_eq!(read(&p), Some([3.5, 1.25, 0.4]));
        std::fs::write(&p, "<svg xmlns='http://www.w3.org/2000/svg' width='100' height='50' viewBox='0 0 1 1'></svg>").unwrap();
        assert_eq!(read(&p), None);
        std::fs::remove_file(&p).ok();
        let f = Figs::new(None);
        let c = Ink { ink: [1; 4], view: [2; 4], accent: [3; 4] };
        assert!(matches!(f.get(Kind::Inline, "x", c), Now::Waits) && matches!(f.get(Kind::Math, &"x".repeat(LONG + 1), c), Now::Bad(_)) && !f.take());
        f.turn(3);
        assert!(f.is_open(3) && !f.is_open(4));
    }
}
