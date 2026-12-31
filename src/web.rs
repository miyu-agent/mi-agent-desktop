//! The browser page's other half. A program of its own runs Chrome or Chromium without a window (see `web/`): it's started once a page is to be shown,
//! and is gone with it. This only holds what it tells, and the frames it hands over.
//!
//! The AI comes to it through a socket. That's there from the start, so that it can open the page itself, but only waits until somebody does come.

use crate::words::tr;
use std::io::{BufRead, BufReader, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixListener;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering::Release};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use qingqi::edit::TextEdit;
use qingqi::paint::{Apart, Bytes, Pixels};
use qingqi::window::Waker;
use serde_json::{Value, json};

/// Where frames are, as `web/src/shared.rs` has it.
const SLOTS: usize = 3;
const ROOM: usize = 64 << 20;
const PAGE: usize = 4096;
/// Where Chrome and Chromium are themselves. What's in the PATH starts them with whatever the user has written down for their windows.
const PLACES: [&str; 5] = ["/opt/google/chrome/chrome", "/usr/lib/chromium/chromium", "/usr/lib/chromium-browser/chromium-browser", "/usr/lib64/chromium-browser/chromium-browser", "/usr/lib64/chromium/chromium"];
const NAMES: [&str; 4] = ["google-chrome-stable", "google-chrome", "chromium", "chromium-browser"];

/// The program to use: what the settings say, or the first there is.
pub fn find(own: &str) -> Option<PathBuf> {
    let runs = |p: &Path| { use std::os::unix::fs::PermissionsExt; std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0) };
    let by_name = |n: &str| std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).map(|d| d.join(n)).find(|p| runs(p));
    match own {
        "off" => None,
        "" | "auto" => PLACES.iter().map(PathBuf::from).find(|p| runs(p)).or_else(|| NAMES.iter().find_map(|n| by_name(n))),
        p if p.contains('/') => Some(PathBuf::from(p)).filter(|p| runs(p)),
        n => by_name(n),
    }
}
/// The program beside this one, or where it's installed.
fn helper() -> Option<PathBuf> {
    let own = std::env::current_exe().ok()?;
    [own.with_file_name("litemiyu-desktop-web"), "/usr/lib/litemiyu-desktop/web".into()].into_iter().find(|p| p.is_file())
}

struct Map { at: *mut u8, #[allow(dead_code)] fd: OwnedFd }
// SAFETY: what's in it is only read, apart from the flags, which are atomic.
unsafe impl Send for Map {}
unsafe impl Sync for Map {}
impl Map {
    fn new() -> Option<Arc<Self>> {
        // SAFETY: a new file without a name, which is as large as it's mapped. Its pages exist once something is written there.
        unsafe {
            let fd = libc::memfd_create(c"frames".as_ptr(), libc::MFD_CLOEXEC);
            if fd < 0 { return None; }
            let fd = OwnedFd::from_raw_fd(fd);
            if libc::ftruncate(fd.as_raw_fd(), (PAGE + ROOM * SLOTS) as i64) != 0 { return None; }
            let at = libc::mmap(std::ptr::null_mut(), PAGE + ROOM * SLOTS, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd.as_raw_fd(), 0);
            (at != libc::MAP_FAILED).then(|| Arc::new(Map { at: at.cast(), fd }))
        }
    }
}
impl Drop for Map { fn drop(&mut self) { unsafe { libc::munmap(self.at.cast(), PAGE + ROOM * SLOTS); } } }
/// A frame that's ours until this is dropped.
struct Lent { map: Arc<Map>, i: usize, len: usize }
impl AsRef<[u8]> for Lent { fn as_ref(&self) -> &[u8] { unsafe { std::slice::from_raw_parts(self.map.at.add(PAGE + self.i * ROOM), self.len) } } }
impl Drop for Lent { fn drop(&mut self) { unsafe { &*self.map.at.add(self.i * 4).cast::<AtomicU32>() }.store(0, Release); } }

struct Link { to: Sender<String>, from: Receiver<Option<Value>>, map: Arc<Map> }

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Tab { pub id: u32, pub title: String, pub url: String, pub loading: bool, pub crashed: bool }
#[derive(Clone, PartialEq, Debug)]
pub struct Asks { pub kind: String, pub text: String }
/// What's to be done about something, by whoever has the window.
#[derive(Debug)]
pub enum News { Copy { text: String, html: Option<String> }, /** What's under the pointer, and where that is. */ Menu(Value), /** A list of choices. */ Choose(Value), /** Files are wanted, and maybe several. */ Files(Value), Saved(String), Say(String), /** It's to be looked at now. */ Front, /** It has ended by itself, and why. */ Failed, /** The last tab is closed. */ Over }
/// What's written in: the page, the address, or the answer to what the page asks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum At { Page, Address, Reply }

/// How it's to be run.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct How { pub program: String, pub search: String, pub args: String }

pub const GOOGLE: &str = "https://www.google.com/search?q=%s";
pub const BING: &str = "https://www.bing.com/search?q=%s";
/// What words are looked for with, `auto` being the one that can be reached from where this computer is.
pub fn engine(s: &str) -> &str { if s != "auto" { s } else if zone(std::env::var("TZ").ok().as_deref(), Path::new("/etc/localtime")).is_some_and(|z| is_mainland(&z)) { BING } else { GOOGLE } }
/// Shanghai's time, by any of its names.
fn is_mainland(zone: &str) -> bool { matches!(zone, "PRC" | "Asia/Shanghai" | "Asia/Chongqing" | "Asia/Chungking" | "Asia/Harbin" | "Asia/Urumqi" | "Asia/Kashgar") }
/// The name of the time zone: what the variable says, or else the file that the system's own is. None if that has no name.
fn zone(var: Option<&str>, system: &Path) -> Option<String> {
    let of = |p: &str| p.rsplit_once("zoneinfo/").map(|(_, z)| z.trim_start_matches("posix/").trim_start_matches("right/").to_owned());
    let link = |p: &Path| of(&std::fs::read_link(p).ok()?.to_string_lossy());
    match var.map(|v| v.trim_start_matches(':')).filter(|v| !v.is_empty()) { Some(p) if p.starts_with('/') => of(p).or_else(|| link(Path::new(p))), Some(z) => Some(z.into()), None => link(system) }
}

pub struct Web {
    how: How, program: Option<PathBuf>, waker: Option<Waker>, link: Option<Link>,
    /** Where the AI comes in, what it has to say there, and whoever waits for it to come. */ door: Option<(PathBuf, UnixListener, String, Sender<()>)>, calls: Arc<Mutex<bool>>,
    pub tabs: Vec<Tab>, pub on: u32, pub back: bool, pub fwd: bool, pub zoom: f64,
    pub frame: Option<Rc<Pixels>>, /** How many of its pixels a point of the page has. */ pub dense: f64, new: bool, count: u32,
    /** The pointer's shape, and where the link under it leads. */ pub cursor: String, pub over: String,
    /** Where text is written in the page, from its corner, and whether that's a secret. */ pub write: Option<([f32; 4], bool)>,
    pub asks: Option<Asks>, pub ai: Option<(String, Option<[f32; 2]>)>, pub halted: bool, pub failed: Option<String>,
    pub at: At, pub address: TextEdit, pub reply: TextEdit, /** The size it was last told, whether it's seen, and how dark it is. */ fit: [f32; 3], /** Another one that isn't told yet, since when it's that, and since when it isn't the one that was told. */ fits: Option<([f32; 3], Instant, Instant)>, sees: bool, dark: bool, pub news: Vec<News>,
}
/// A size that stays as long as this is told, and one that changes all the while as often as that.
const STAYS: Duration = Duration::from_millis(80);
const GOES_ON: Duration = Duration::from_millis(400);
/// Another text in a field, without anything to undo.
fn put(e: &mut TextEdit, s: &str) { *e = TextEdit::upto(8000); e.insert(s); }
impl Web {
    pub fn new(waker: Option<Waker>, how: How) -> Self {
        Web { program: None, how, waker, link: None, door: None, calls: Arc::default(), tabs: vec![], on: 0, back: false, fwd: false, zoom: 1.0, frame: None, dense: 1.0, new: false, count: 0, cursor: String::new(), over: String::new(), write: None, asks: None, ai: None, halted: false, failed: None, at: At::Page, address: TextEdit::upto(8000), reply: TextEdit::upto(8000), fit: [0.0; 3], fits: None, sees: true, dark: false, news: vec![] }
    }
    /// Looks for Chrome, and lets the AI in if it's there.
    pub fn begin(&mut self) { self.program = find(&self.how.program).filter(|_| helper().is_some()); if self.program.is_some() && self.door.is_none() { self.door = self.open_door(); } }
    pub fn set(&mut self, how: How) { if how != self.how { if how.search != self.how.search { self.tell("engine", json!({ "search": engine(&how.search) })); } self.how = how; self.begin(); } }
    /// There's a browser that can be used. Without one there's no such page.
    pub fn is_there(&self) -> bool { self.program.is_some() }
    pub fn runs(&self) -> bool { self.link.is_some() }
    pub fn tab(&self) -> Option<&Tab> { self.tabs.iter().find(|t| t.id == self.on) }
    pub fn line(&mut self) -> Option<&mut TextEdit> { match self.at { At::Page => None, At::Address => Some(&mut self.address), At::Reply => Some(&mut self.reply) } }

    /// What LiteMiyu is told, so that the AI finds it. It starts nothing until then.
    pub fn server(&self) -> Option<Value> {
        let (at, _, key, _) = self.door.as_ref().filter(|_| self.is_there())?;
        Some(json!({ "name": "desktop-browser", "command": helper()?, "args": ["mcp", at], "env": [{ "name": "LMD_WEB_KEY", "value": key }] }))
    }
    fn open_door(&self) -> Option<(PathBuf, UnixListener, String, Sender<()>)> {
        use std::os::unix::fs::DirBuilderExt;
        let w = self.waker.clone()?;
        let dir = PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR")?).join("litemiyu-desktop");
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir).ok()?;
        let at = dir.join(format!("browser-{}", std::process::id()));
        std::fs::remove_file(&at).ok();
        let l = UnixListener::bind(&at).ok()?;
        let mut b = [0u8; 16];
        // SAFETY: as long as said.
        if unsafe { libc::getrandom(b.as_mut_ptr().cast(), b.len(), 0) } != 16 { return None; }
        // Whoever comes is only let in by the program that knows what they want. All that happens here is that it's started.
        let (again, waits) = channel::<()>();
        let (fd, calls) = (l.as_raw_fd(), self.calls.clone());
        std::thread::Builder::new().stack_size(64 << 10).spawn(move || loop {
            let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            let n = unsafe { libc::poll(&mut p, 1, -1) };
            if n < 0 { continue; }
            *calls.lock().unwrap() = true;
            w.wake();
            if waits.recv().is_err() { return; }
        }).ok()?;
        Some((at, l, b.iter().map(|b| format!("{b:02x}")).collect(), again))
    }
    /// Nobody could be let in, so they needn't wait.
    fn turn_away(&mut self) {
        let Some((_, l, _, again)) = &self.door else { return };
        l.set_nonblocking(true).ok();
        while l.accept().is_ok() {}
        l.set_nonblocking(false).ok();
        again.send(()).ok();
    }

    /// Starts it, if it isn't there yet. The size is known once it has been drawn.
    fn start(&mut self) {
        if self.link.is_some() { return; }
        self.failed = None;
        let (Some(p), Some(h), Some(w), Some(map)) = (&self.program, helper(), self.waker.clone(), Map::new()) else { return };
        let (frames, calls) = (map.fd.as_raw_fd(), self.door.as_ref().map(|d| d.1.as_raw_fd()));
        let mut c = Command::new(h);
        c.arg("serve").arg(frames.to_string()).arg(calls.map_or("-".into(), |c| c.to_string())).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        // SAFETY: only system calls, between fork and exec. The two are for it alone.
        unsafe { c.pre_exec(move || { for f in [Some(frames), calls].into_iter().flatten() { if libc::fcntl(f, libc::F_SETFD, 0) < 0 { return Err(std::io::Error::last_os_error()); } } Ok(()) }); }
        let mut child = match c.spawn() { Ok(c) => c, Err(e) => { self.failed = Some(e.to_string()); return; } };
        let (mut stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (to, lines) = channel::<String>();
        // It sees that this is gone when nothing can come from here any more, however that happened, and ends with Chrome.
        std::thread::spawn(move || for l in lines { if stdin.write_all(l.as_bytes()).is_err() { return; } });
        let (say, from) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines() { let Ok(l) = l else { break }; if let Ok(v) = serde_json::from_str(&l) { if say.send(Some(v)).is_err() { break; } w.wake(); } }
            say.send(None).ok();
            w.wake();
            child.wait().ok();
        });
        let set = json!({ "program": p, "profile": qingqi::data_dir().join("litemiyu-desktop/browser"), "downloads": downloads(), "w": self.fit[0].max(1.0), "h": self.fit[1].max(1.0), "k": self.fit[2].max(1.0), "dark": self.dark, "halted": self.halted, "search": engine(&self.how.search), "language": std::env::var("LANG").unwrap_or_default().split('.').next().unwrap_or_default().replace('_', "-"), "key": self.door.as_ref().map(|d| &d.2), "args": self.how.args.split_whitespace().collect::<Vec<_>>() });
        to.send(format!("{set}\n")).ok();
        if !self.sees { to.send(format!("{}\n", json!({ "do": "see", "on": false }))).ok(); }
        self.link = Some(Link { to, from, map });
    }
    /// Has it do something. It's started for that if it has to be.
    pub fn tell(&mut self, what: &str, mut v: Value) {
        if !v.is_object() { v = json!({}); }
        v["do"] = what.into();
        if let Some(l) = &self.link { l.to.send(format!("{v}\n")).ok(); }
    }
    /// What to do with the files that the page wants, once the user has chosen some.
    pub fn files(&self, v: Value) -> Option<impl FnOnce(Vec<PathBuf>) + Send + use<>> {
        let to = self.link.as_ref()?.to.clone();
        Some(move |mut p: Vec<PathBuf>| {
            if v["many"] != true { p.truncate(1); }
            to.send(format!("{}\n", json!({ "do": "files", "session": v["session"], "node": v["node"], "paths": p }))).ok();
        })
    }
    /// Where the address is written, it's the page's own again.
    pub fn restore(&mut self) { let u = self.tab().map(|t| t.url.clone()).unwrap_or_default(); put(&mut self.address, if u == "about:blank" { "" } else { &u }); }
    /// Opens an address, or looks for words.
    pub fn go(&mut self, to: &str, new: bool) { self.start(); self.tell("go", json!({ "to": to, "new": new })); }
    /// Ends it, and Chrome with it.
    pub fn end(&mut self) { self.tell("end", json!({})); self.gone(); }
    fn gone(&mut self) {
        self.link = None;
        (self.tabs, self.on, self.back, self.fwd, self.zoom) = (vec![], 0, false, false, 1.0);
        (self.frame, self.write, self.asks, self.ai, self.at) = (None, None, None, None, At::Page);
        self.cursor.clear(); self.over.clear(); put(&mut self.address, "");
        self.turn_away();
    }
    /// How much it's likely to have once it's shown.
    pub fn expect(&mut self, w: f32, h: f32, k: f32) { self.fit = [w, h, k]; }
    /// How much room the page has, in points, and how many pixels one has. Every other size has the page laid out anew, so it's told once that stays, and now and then while it goes on changing. While it `moves` by itself it's soon where it goes, and only that is told.
    pub fn fit(&mut self, w: f32, h: f32, k: f32, moves: bool) {
        let (to, now) = ([w, h, k], Instant::now());
        if self.fit == to || w < 1.0 || h < 1.0 { self.fits = None; return; }
        if moves { self.fits = Some((to, now, now)); return; }
        let since = self.fits.map_or(now, |f| f.2);
        self.fits = Some(self.fits.filter(|f| f.0 == to).unwrap_or((to, now, since)));
        if self.link.is_none() || self.due().is_some_and(|d| d.is_zero()) { (self.fit, self.fits) = (to, None); self.tell("fit", json!({ "w": w, "h": h, "k": k })); }
    }
    /// It isn't in sight, and no size is to be told.
    pub fn unfit(&mut self) { self.fits = None; }
    /// When a size is to be told that wasn't yet.
    pub fn due(&self) -> Option<Duration> { self.fits.map(|(_, at, since)| (at + STAYS).min(since + GOES_ON).saturating_duration_since(Instant::now())) }
    pub fn see(&mut self, on: bool) { if self.sees != on { self.sees = on; self.tell("see", json!({ "on": on })); } }
    pub fn shade(&mut self, dark: bool) { if self.dark != dark { self.dark = dark; self.tell("dark", json!({ "on": dark })); } }
    /// The last frame is on the screen, so there may be another one.
    pub fn shown(&mut self) { if std::mem::take(&mut self.new) { self.tell("shown", json!({})); } }

    /// Takes in what it has told. True if there's something new to be seen.
    pub fn take(&mut self) -> bool {
        let mut any = false;
        if std::mem::take(&mut *self.calls.lock().unwrap()) { self.failed = None; if self.link.is_none() && !self.halted { self.start(); } if self.link.is_none() { self.turn_away(); } any = true; }
        while let Some(m) = self.link.as_ref().and_then(|l| l.from.try_recv().ok()) {
            any = true;
            let Some(v) = m else { if self.link.is_some() { let why = self.failed.clone().unwrap_or_default(); self.gone(); self.failed = Some(why); self.news.push(News::Failed); } break };
            self.hear(v);
        }
        any
    }
    fn hear(&mut self, mut v: Value) {
        let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        if let Some(f) = v["frame"].as_array() {
            let n = |i: usize| f[i].as_f64().unwrap_or(0.0);
            let (i, w, h) = (n(0) as usize, n(1) as usize, n(2) as usize);
            if i >= SLOTS || w * h * 4 > ROOM || w == 0 || h == 0 { return; }
            let lent = Lent { map: self.link.as_ref().unwrap().map.clone(), i, len: w * h * 4 };
            // Numbers of their own, far from those of other pictures.
            self.count = (self.count + 1) % (1 << 28);
            self.frame = Some(Rc::new(Pixels { id: 0xC000_0000 | self.count, w: w as u32, h: h as u32, mask: false, data: Bytes::Lent(Box::new(lent)), apart: Some(Apart { row: w as u32, solid: true }) }));
            (self.dense, self.new) = (n(3), true);
            return;
        }
        if let Some(t) = v["tabs"].as_array() {
            let had = !self.tabs.is_empty();
            let (was, url) = (self.on, self.tab().map(|t| t.url.clone()));
            self.tabs = t.iter().map(|t| Tab { id: t["id"].as_u64().unwrap_or(0) as u32, title: s(&t["title"]), url: s(&t["url"]), loading: t["loading"] == true, crashed: t["crashed"] == true }).collect();
            (self.on, self.back, self.fwd, self.zoom) = (v["on"].as_u64().unwrap_or(0) as u32, v["back"] == true, v["fwd"] == true, v["zoom"].as_f64().unwrap_or(1.0));
            let now = self.tab().map(|t| t.url.clone()).unwrap_or_default();
            // What's being written there stays, unless it's about another tab.
            if was != self.on || url.as_deref() != Some(&now) && self.at != At::Address { put(&mut self.address, if now == "about:blank" { "" } else { &now }); }
            if was != self.on { self.frame = self.frame.take().filter(|_| was != 0 && self.on != 0); if now == "about:blank" && was != 0 { self.at = At::Address; } }
            if had && self.tabs.is_empty() { self.end(); self.news.push(News::Over); }
            return;
        }
        if let Some(c) = v["cursor"].as_str() { self.cursor = c.into(); self.over = s(&v["link"]); return; }
        if v.get("ai").is_some() {
            self.ai = v["ai"].is_object().then(|| (s(&v["ai"]["what"]), v["ai"]["at"].as_array().map(|a| [a[0].as_f64().unwrap_or(0.0) as f32, a[1].as_f64().unwrap_or(0.0) as f32])));
            self.halted = v["halted"] == true;
            return;
        }
        if let Some(w) = v.get("write") {
            self.write = w["at"].as_array().map(|a| (std::array::from_fn(|i| a.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32), w["secret"] == true));
        }
        if let Some(a) = v.get("asks") {
            self.asks = a.is_object().then(|| Asks { kind: s(&a["kind"]), text: s(&a["text"]) });
            if a["kind"] == "prompt" { put(&mut self.reply, &s(&a["preset"])); self.reply.set_selection(0, usize::MAX); self.at = At::Reply; } else if self.at == At::Reply { self.at = At::Page; }
        }
        for k in ["menu", "choose", "files"] { if v[k].is_object() { let x = v[k].take(); self.news.push(match k { "menu" => News::Menu(x), "choose" => News::Choose(x), _ => News::Files(x) }); } }
        if v["copy"].is_object() { self.news.push(News::Copy { text: s(&v["copy"]["text"]), html: v["copy"]["html"].as_str().map(str::to_owned) }); }
        if v["front"] == true { self.news.push(News::Front); }
        let d = &v["download"];
        match d["state"].as_str() { Some("done") => self.news.push(News::Saved(s(&d["name"]))), Some("begins") => self.news.push(News::Say(tr!("正在下载 {}", s(&d["name"])))), Some(_) => self.news.push(News::Say(tr!("{} 没有下载完", s(&d["name"])))), None => {} }
        if let Some(f) = v["failed"].as_str() { self.failed = Some(f.into()); }
    }
}
impl Drop for Web { fn drop(&mut self) { self.tell("end", json!({})); if let Some((at, ..)) = &self.door { std::fs::remove_file(at).ok(); } } }

/// Where downloads go on this desktop.
fn downloads() -> PathBuf {
    let home = qingqi::home();
    let own = std::fs::read_to_string(qingqi::config_dir().join("user-dirs.dirs")).unwrap_or_default();
    own.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR=")).map(|v| v.trim_matches('"')).map(|v| v.strip_prefix("$HOME/").map_or_else(|| PathBuf::from(v), |r| home.join(r))).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join("Downloads"))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn web() -> Web { let mut w = Web::new(None, How::default()); w.link = Some(Link { to: channel().0, from: channel().1, map: Map::new().unwrap() }); w }
    #[test]
    fn where_it_is_says_what_words_are_looked_for_with() {
        let d = std::env::temp_dir().join(format!("lm-zone-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let system = |to: &str| { let l = d.join("localtime"); std::fs::remove_file(&l).ok(); std::os::unix::fs::symlink(to, &l).unwrap(); l };
        let of = |var: Option<&str>, l: &Path| zone(var, l).is_some_and(|z| is_mainland(&z));
        let (here, there) = (system("../usr/share/zoneinfo/Asia/Shanghai"), d.join("other"));
        std::os::unix::fs::symlink("/usr/share/zoneinfo/Asia/Tokyo", &there).ok();
        assert_eq!([of(None, &here), of(Some(""), &here), of(None, &there)], [true, true, false]);
        // The variable comes first, in each way it can be written.
        assert_eq!([Some("Asia/Tokyo"), Some("UTC"), Some("CST-8")].map(|v| of(v, &here)), [false; 3]);
        assert_eq!([Some("Asia/Shanghai"), Some(":Asia/Urumqi"), Some("PRC"), Some("/usr/share/zoneinfo/Asia/Harbin"), Some(":/usr/share/zoneinfo/posix/Asia/Kashgar"), here.to_str()].map(|v| of(v, &there)), [true; 6]);
        // Not a link, or there's none.
        std::fs::remove_file(&here).unwrap(); std::fs::write(&here, "TZif").unwrap();
        assert_eq!([of(None, &here), of(None, &d.join("gone")), of(None, &system("/usr/share/zoneinfo/PRC")), of(None, &system("/usr/share/zoneinfo/Asia/Hong_Kong"))], [false, false, true, false]);
        assert_eq!(engine("https://x/?q=%s"), "https://x/?q=%s");
        std::fs::remove_dir_all(&d).ok();
    }
    #[test]
    fn a_size_is_told_once_it_stays() {
        let mut w = web();
        let (to, told) = channel();
        w.link.as_mut().unwrap().to = to;
        let sizes = || told.try_iter().map(|s| serde_json::from_str::<Value>(&s).unwrap()["w"].as_f64().unwrap() as u32).collect::<Vec<u32>>();
        for i in 0..5 { w.fit(500.0 + i as f32, 400.0, 1.0, false); assert!(w.due().is_some_and(|d| d <= STAYS)); }
        assert!(sizes().is_empty());
        std::thread::sleep(STAYS);
        w.fit(504.0, 400.0, 1.0, false);
        assert_eq!((sizes(), w.due()), (vec![504], None));
        // It never stays, and is told now and then. Where it was before, there's nothing to tell.
        let from = Instant::now();
        let mut i = 0.0;
        while from.elapsed() < GOES_ON * 2 + STAYS { i += 1.0; w.fit(600.0 + i, 400.0, 1.0, false); std::thread::sleep(Duration::from_millis(10)); }
        assert_eq!(sizes().len(), 2);
        // On its way from one place to another it's not told at all.
        for i in 0..12 { w.fit(300.0 + (i / 6) as f32, 400.0, 1.0, true); std::thread::sleep(Duration::from_millis(20)); }
        assert!(sizes().is_empty());
        w.fit(700.5, 400.0, 1.0, false); w.unfit();
        assert_eq!(w.due(), None);
    }
    #[test]
    fn frames_are_given_back() {
        let mut w = web();
        let map = w.link.as_ref().unwrap().map.clone();
        let flag = |i: usize| unsafe { &*map.at.add(i * 4).cast::<AtomicU32>() }.load(std::sync::atomic::Ordering::Acquire);
        for i in 0..2 { unsafe { &*map.at.add(i * 4).cast::<AtomicU32>() }.store(1, Release); }
        w.hear(json!({ "frame": [0, 2, 2, 1.0] }));
        let first = w.frame.clone().unwrap();
        w.hear(json!({ "frame": [1, 2, 1, 1.5] }));
        assert_eq!((flag(0), flag(1), w.dense), (1, 1, 1.5));
        assert_ne!(first.id, w.frame.as_ref().unwrap().id);
        drop(first);
        assert_eq!((flag(0), flag(1)), (0, 1));
        // What makes no sense isn't looked at.
        for f in [json!([3, 1, 1, 1.0]), json!([0, 100_000, 100_000, 1.0]), json!([0, 0, 1, 1.0])] { w.hear(json!({ "frame": f })); }
        assert_eq!(w.frame.as_ref().unwrap().h, 1);
    }
    #[test]
    fn what_is_written_stays() {
        let mut w = web();
        let tabs = |on: u32, url: &str| json!({ "tabs": [{ "id": 1, "url": url, "title": "" }, { "id": 2, "url": "http://b/", "title": "" }], "on": on, "zoom": 1.0 });
        w.at = At::Page;
        w.hear(tabs(1, "http://a/"));
        assert_eq!(w.address.text, "http://a/");
        w.at = At::Address; put(&mut w.address, "half");
        w.hear(tabs(1, "http://a/2"));
        assert_eq!(w.address.text, "half");
        w.hear(tabs(2, "http://a/2"));
        assert_eq!(w.address.text, "http://b/");
        w.hear(json!({ "asks": { "kind": "prompt", "text": "?", "preset": "x" } }));
        assert_eq!((w.at, &*w.reply.text), (At::Reply, "x"));
        w.hear(json!({ "write": null, "asks": null }));
        assert_eq!((w.at, w.asks.is_none()), (At::Page, true));
    }
    #[test]
    fn only_what_can_run_is_a_browser() {
        assert_eq!(find("off"), None);
        assert_eq!(find("/etc/hostname"), None);
        assert_eq!(find("/usr/bin/true"), Some("/usr/bin/true".into()));
        assert_eq!(find("true").map(|p| p.file_name().unwrap().to_owned()), Some("true".into()));
    }
}
