//! Files that are named in a text: where they're written, whether they're there, and how they're opened.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use qingqi::window::Waker;

/// Longer texts aren't looked through, and no more than so many are found in one.
const LONG: usize = 256 << 10;
const MANY: usize = 1000;
/// One that wasn't there is looked for again after this, once it's seen anew.
const AGAIN: Duration = Duration::from_secs(2);

/// What can't be in a path that's written without quotes, as in mi.
fn ends(c: char) -> bool { c.is_whitespace() || c.is_control() || matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`' | '|' | ';' | ':' | ',' | '*' | '?' | '$' | '&' | '=' | '!' | '\\' | '#' | '“' | '”' | '‘' | '’' | '「' | '」' | '『' | '』' | '（' | '）' | '《' | '》' | '【' | '】' | '，' | '。' | '；' | '：' | '、' | '？' | '！' | '…' | '—' | '·' | '\u{fffc}') }
/// Whether it's written like one: with a slash, or with an ending.
fn like(s: &str) -> bool {
    if s.starts_with("//") || s.starts_with('-') || s.len() > 1024 { return false; }
    if s.contains('/') { return s.chars().any(char::is_alphanumeric); }
    s.rsplit_once('.').is_some_and(|(a, b)| !a.is_empty() && (1..=8).contains(&b.len()) && b.starts_with(|c: char| c.is_ascii_alphabetic()) && b.chars().all(|c| c.is_ascii_alphanumeric()))
}
/// Where paths are in a text. Where one ends isn't always clear in Chinese, so they may lie over each other: the longer one comes first.
pub fn spans(t: &str) -> Vec<Range<usize>> {
    let mut v: Vec<Range<usize>> = vec![];
    if t.len() > LONG { return v; }
    let mut add = |a: usize, b: usize| {
        let b = a + t[a..b].trim_end_matches('.').len();
        if like(&t[a..b]) && !v.contains(&(a..b)) { v.push(a..b); }
        v.len() < MANY
    };
    let mut from = 0;
    for (i, c) in t.char_indices().chain([(t.len(), ' ')]) {
        if !ends(c) { continue; }
        let a = std::mem::replace(&mut from, i + c.len_utf8());
        if a >= i { continue; }
        if !add(a, i) { break; }
        if t[a..i].is_ascii() { continue; }
        // `在/home/a.html里`
        let mut run = None;
        for (j, c) in t[a..i].char_indices().map(|(j, c)| (a + j, c)).chain([(i, '一')]) {
            if c.is_ascii() { run.get_or_insert(j); } else if let Some(r) = run.take() { add(r, j); }
        }
    }
    v
}
pub fn full(s: &str, dir: &Path) -> PathBuf { if s == "~" { qingqi::home() } else if let Some(r) = s.strip_prefix("~/") { qingqi::home().join(r) } else { dir.join(s.strip_prefix("./").unwrap_or(s)) } }

type News = Arc<Mutex<Vec<(PathBuf, bool)>>>;
/// Which of them there are. Somebody else looks, as a disk may take its time.
pub struct Paths { kept: RefCell<HashMap<PathBuf, (bool, Instant)>>, wants: RefCell<HashSet<PathBuf>>, asked: RefCell<HashSet<PathBuf>>, news: News, threads: Cell<Option<Arc<()>>>, waker: Option<Waker> }
impl Paths {
    pub fn new(waker: Option<Waker>) -> Self { Paths { kept: Default::default(), wants: Default::default(), asked: Default::default(), news: Default::default(), threads: Default::default(), waker } }
    /// Whether it's there, as far as that's known. It's looked for if it isn't.
    pub fn is(&self, p: &Path) -> bool {
        let known = self.kept.borrow().get(p).copied();
        if known.is_none_or(|(on, at)| !on && at.elapsed() > AGAIN) && !self.asked.borrow().contains(p) { self.wants.borrow_mut().insert(p.into()); }
        known.is_some_and(|k| k.0)
    }
    /// Has those looked for that were asked about since the last time.
    pub fn look(&self) {
        let Some(w) = self.waker.clone() else { return };
        if self.wants.borrow().is_empty() { return; }
        // Some disk doesn't answer. No more threads are to wait for it.
        let on = self.threads.take().unwrap_or_default();
        self.threads.set(Some(on.clone()));
        if Arc::strong_count(&on) > 6 { return; }
        let v: Vec<PathBuf> = self.wants.borrow_mut().drain().collect();
        self.asked.borrow_mut().extend(v.iter().cloned());
        let news = self.news.clone();
        std::thread::spawn(move || {
            let _on = on;
            let found: Vec<(PathBuf, bool)> = v.into_iter().map(|p| { let on = p.exists(); (p, on) }).collect();
            news.lock().unwrap().extend(found);
            w.wake();
        });
    }
    /// Takes in what was found. True if one is there that wasn't known to be.
    pub fn take(&self) -> bool {
        let v = std::mem::take(&mut *self.news.lock().unwrap());
        let mut any = false;
        // Those in sight are looked for once more, which nobody notices.
        if self.kept.borrow().len() > 4 * MANY { self.kept.borrow_mut().clear(); }
        for (p, on) in v { self.asked.borrow_mut().remove(&p); any |= on && !self.kept.borrow().get(&p).is_some_and(|k| k.0); self.kept.borrow_mut().insert(p, (on, Instant::now())); }
        any
    }
}

/// Endings of what's made to be looked at, and not to be worked on.
const SHOWN: &str = " html htm xhtml pdf png jpg jpeg webp gif svg bmp avif ico tiff mp4 webm mkv mov mp3 wav ogg flac m4a doc docx xls xlsx ppt pptx odt ods odp epub md csv ";
/// Those that would run something, as in mi.
const RUNS: &str = " desktop exe msi msp bat cmd lnk url reg hta vbs vbe jar jnlp appimage ";
fn ending(p: &Path) -> String { p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase()) }
pub fn among(p: &Path, v: &str) -> bool { let e = ending(p); !e.is_empty() && v.contains(&format!(" {e} ")) }
/// Opening it could run it. Then its folder is opened.
pub fn runs(p: &Path) -> bool {
    use std::io::Read;
    use std::os::unix::fs::PermissionsExt;
    let Ok(m) = std::fs::metadata(p) else { return false };
    if m.is_dir() { return false; }
    if !m.is_file() || m.permissions().mode() & 0o111 != 0 || among(p, RUNS) { return true; }
    let mut b = [0; 64];
    let n = std::fs::File::open(p).and_then(|mut f| f.read(&mut b)).unwrap_or(0);
    let b = &b[..n];
    [&b"\x7fELF"[..], b"MZ", b"[Desktop Entry]", b"!<arch>\ndebian", b"\xed\xab\xee\xdb"].iter().any(|s| b.starts_with(s))
}
/// Opens a file, or the folder it's in if opening it could run something. True if it was the folder.
pub fn show(with: &str, p: &Path) -> Result<bool, String> {
    let other = runs(p);
    open(with, if other { p.parent().unwrap_or(p) } else { p }.as_os_str()).map(|()| other)
}
/// Opens something with the program the user has for that: `with`, if mi was told one, and otherwise the desktop's.
pub fn open(with: &str, what: &std::ffi::OsStr) -> Result<(), String> {
    let mut v = with.split_whitespace();
    let mut c = match v.next() { Some(p) => { let mut c = Command::new(p); c.args(v); c } None => { let mut c = Command::new("gio"); c.arg("open"); c } };
    qingqi::apps::spawn(c.arg(what))
}

/// A place in a file: below a title, or a line.
#[derive(Clone, PartialEq, Debug)]
pub enum Spot { Title(String), Line(u32) }
/// How a title is written in an address: small, without signs, and with lines for spaces.
pub fn slug(s: &str) -> String { s.trim().chars().filter_map(|c| if c == ' ' { Some('-') } else if c.is_alphanumeric() || matches!(c, '-' | '_') { Some(c) } else { None }).flat_map(char::to_lowercase).collect() }
/// Without what stands for other letters in an address.
fn decoded(s: &str) -> String { qingqi::from_uri(&format!("file:///{s}")).and_then(|p| p.to_str().map(|p| p[1..].to_owned())).unwrap_or_else(|| s.into()) }
/// What a link is for that isn't about files, like `vscode`. A name with a number after it is a file and a line.
pub fn scheme(u: &str) -> Option<&str> {
    let (s, rest) = u.split_once(':')?;
    let ok = s.len() > 1 && s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-')) && !s.eq_ignore_ascii_case("file");
    (ok && !rest.starts_with(|c: char| c.is_ascii_digit())).then_some(s)
}
/// A line at the end of an address: `L12`, or `L12-L20`.
fn line(s: &str) -> Option<u32> { let s = s.strip_prefix(['L', 'l'])?; let n: String = s.chars().take_while(char::is_ascii_digit).collect(); if s[n.len()..].is_empty() || s[n.len()..].starts_with(['-', 'C']) { n.parse().ok() } else { None } }
/// A line that's named right after a file, as in `a.rs:12`, `a.rs:12:3` and `a.rs#L12`.
pub fn line_after(s: &str) -> Option<u32> {
    if let Some(s) = s.strip_prefix('#') { let n = s.find(|c: char| !c.is_ascii_alphanumeric() && c != '-').unwrap_or(s.len()); return line(&s[..n]).filter(|n| *n > 0); }
    let s = s.strip_prefix(':')?;
    let n = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    if s[n..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') { return None; }
    s[..n].parse().ok().filter(|n| *n > 0)
}
/// What a link leads to that isn't on the net, seen from a folder: files, in the order in which they're to be looked for, and the place in each. It may be written as in an address, or just as the file is called.
pub fn aims(u: &str, dir: &Path) -> Vec<(PathBuf, Option<Spot>)> {
    if scheme(u).is_some() { return vec![]; }
    let near = |s: &str| if s.starts_with('/') { PathBuf::from(s) } else { full(s, dir) };
    let mut v: Vec<(PathBuf, Option<Spot>)> = vec![];
    let mut add = |s: &str, spot: Option<Spot>| if !s.is_empty() { for p in [near(s), near(&decoded(s))] { if !v.iter().any(|o| o.0 == p && o.1 == spot) { v.push((p, spot.clone())); } } };
    let own = u.get(..5).filter(|s| s.eq_ignore_ascii_case("file:")).map(|_| { let r = &u[5..]; r.strip_prefix("//").map_or(r, |r| r.strip_prefix("localhost").unwrap_or(r)) });
    let u = own.unwrap_or(u);
    // `a.md#title`, and then `a.rs:12:3`.
    let (path, place) = u.split_once('#').map_or((u, None), |(p, t)| (p, Some(line(t).map_or_else(|| Spot::Title(slug(&decoded(t))), Spot::Line))));
    add(path, place.clone());
    if place.is_some() { add(u, None); }
    let mut cut = path;
    let mut n = None;
    for _ in 0..2 { if let Some((p, d)) = cut.rsplit_once(':') && let Ok(d) = d.parse::<u32>() { (cut, n) = (p, Some(d)); } }
    if let Some(n) = n { add(cut, Some(Spot::Line(n))); }
    if let Some((p, _)) = path.split_once('?') { add(p, place); }
    v
}

/// Which of those is meant, as far as that can be told without looking for them. What's written may be how a file is called, but most of the time it's an address, and a place in it is one.
pub fn likely(v: &[(PathBuf, Option<Spot>)]) -> Option<&(PathBuf, Option<Spot>)> { v.iter().find(|a| a.1.is_some()).and_then(|s| v.iter().rev().find(|a| a.1 == s.1)).or(v.get(1)).or(v.first()) }
/// As one would say it: without going up and down again.
pub fn plainly(p: &Path) -> PathBuf { use std::path::Component::*; let mut o = PathBuf::new(); for c in p.components() { match c { ParentDir if matches!(o.components().next_back(), Some(Normal(_))) => { o.pop(); } CurDir => {} c => o.push(c) } } o }

/// Files that a turn has named: some to look at, and others.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Named { pub shown: Vec<(PathBuf, u64)>, pub rest: Vec<(PathBuf, u64)> }
impl Named { #[cfg(test)] pub fn is_empty(&self) -> bool { self.shown.is_empty() && self.rest.is_empty() } }
/// Files named in what was `said` and `done` that were written since then, which is in milliseconds since 1970.
pub fn made(said: &str, done: &[String], dir: &Path, since: f64) -> Named {
    let mut m = Named::default();
    if since <= 0.0 { return m; }
    let mut dirs = vec![dir.to_path_buf()];
    // Commands go somewhere else first.
    for c in done { let mut w = c.split_whitespace(); while let Some(a) = w.next() { if a == "cd" && let Some(d) = w.next() { let d = full(d.trim_matches(|c| matches!(c, '"' | '\'' | ';')), dir); if !dirs.contains(&d) && dirs.len() < 8 { dirs.push(d); } } } }
    let mut seen = HashSet::new();
    for t in std::iter::once(said).chain(done.iter().map(String::as_str)) {
        for r in spans(t) {
            for d in &dirs {
                let p = full(&t[r.clone()], d);
                if !seen.insert(p.clone()) || seen.len() > 4 * MANY { continue; }
                let Ok(f) = std::fs::metadata(&p) else { continue };
                let at = f.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
                if !f.is_file() || at + 1000.0 < since { continue; }
                // The same one may be written in two ways.
                let real = p.canonicalize().unwrap_or(p);
                let v = if among(&real, SHOWN) { &mut m.shown } else { &mut m.rest };
                if !v.iter().any(|o| o.0 == real) { v.push((real, f.len())); }
                break;
            }
        }
    }
    m
}
/// It's something to look at with a program of its own, or a text for people.
pub fn is_shown(p: &Path) -> bool { among(p, SHOWN) }
/// How large a file is, for people.
pub fn size(n: u64) -> String { if n < 1000 { format!("{n} B") } else if n < 1_000_000 { format!("{:.1} KB", n as f64 / 1e3) } else if n < 1_000_000_000 { format!("{:.1} MB", n as f64 / 1e6) } else { format!("{:.1} GB", n as f64 / 1e9) } }

#[cfg(test)]
mod tests {
    use super::*;
    fn found(t: &str) -> Vec<&str> { spans(t).into_iter().map(|r| &t[r]).collect() }
    #[test]
    fn a_line_is_named_after_a_file() {
        for (s, n) in [(":120", Some(120)), (":12:3。", Some(12)), (":12-20", Some(12)), ("#L9", Some(9)), ("#L9-L12 里", Some(9)), (": 12", None), (":0", None), (":", None), (":12px", None), (":99999999999", None), ("#标题", None), (" 12", None), ("", None)] { assert_eq!(line_after(s), n, "{s}"); }
    }
    #[test]
    fn they_are_seen_where_they_are() {
        assert_eq!(found("文件在 /home/a/pelican-bicycle.html，打开 `src/main.rs:12` 或 ~/a.txt。"), ["/home/a/pelican-bicycle.html", "src/main.rs", "~/a.txt"]);
        assert_eq!(found("在/etc/hosts里，看 数据/说明.md 和报告.pdf."), ["在/etc/hosts里", "/etc/hosts", "数据/说明.md", "/", ".md", "和报告.pdf", ".pdf"].iter().filter(|s| like(s)).copied().collect::<Vec<_>>());
        assert_eq!(found("见 https://example.com/a.html 0.6s/圈 1.5 e.g. and/or --out=/x/y"), ["0.6s/圈", "0.6s/", "e.g", "and/or", "/x/y"]);
        assert!(found("").is_empty() && found("...").is_empty() && found(&"a/".repeat(LONG)).is_empty());
        assert_eq!(full("~/x", Path::new("/d")), qingqi::home().join("x"));
        assert_eq!([full("./x", Path::new("/d")), full("/x", Path::new("/d")), full("a/b", Path::new("/d"))], ["/d/x", "/x", "/d/a/b"].map(PathBuf::from));
    }
    #[test]
    fn links_lead_to_files() {
        let at = |u: &str| aims(u, Path::new("/d/e")).into_iter().map(|(p, s)| format!("{}{}", p.display(), match s { Some(Spot::Title(t)) => format!(" #{t}"), Some(Spot::Line(n)) => format!(" :{n}"), None => String::new() })).collect::<Vec<_>>();
        assert_eq!(at("a.md"), ["/d/e/a.md"]);
        assert_eq!(at("./b/%E5%9B%BE.png")[..], ["/d/e/b/%E5%9B%BE.png", "/d/e/b/图.png"]);
        assert_eq!(at("/x/a%20b.md#%E4%B8%80-B")[..2], ["/x/a%20b.md #一-b", "/x/a b.md #一-b"]);
        assert_eq!(at("file:///x/a.rs#L12-L20")[0], "/x/a.rs :12");
        assert_eq!(at("file://localhost/x/y")[0], "/x/y");
        assert_eq!(at("src/a.rs:12:3"), ["/d/e/src/a.rs:12:3", "/d/e/src/a.rs :12"]);
        assert_eq!(at("main.rs:7")[1], "/d/e/main.rs :7");
        assert_eq!(at("~/x")[0], qingqi::home().join("x").display().to_string());
        assert_eq!(at("a.md?raw=1#一")[..].last().unwrap(), "/d/e/a.md #一");
        let best = |u: &str| likely(&aims(u, Path::new("/d"))).map(|a| a.0.display().to_string()).unwrap_or_default();
        assert_eq!([best("a%20b.md#x"), best("a.rs:3"), best("a%20b"), best("a")], ["/d/a b.md", "/d/a.rs", "/d/a b", "/d/a"]);
        assert_eq!(plainly(Path::new("/a/b/../c/./d")), Path::new("/a/c/d"));
        assert!(at("vscode://file/x").is_empty() && at("javascript:alert(1)").is_empty() && at("").is_empty() && scheme("tel:-1") == Some("tel"));
        assert_eq!([slug("一、怎么 用 it's (A_b)"), slug("C++ & Rust")], ["一怎么-用-its-a_b", "c--rust"]);
    }
    #[test]
    fn what_was_made_is_known() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("lmd-made-{}", std::process::id())).join("x");
        std::fs::create_dir_all(d.join("sub")).unwrap();
        let d = d.canonicalize().unwrap();
        for f in ["old.html", "page.html", "sub/a.rs", "sub/图.png", "run.sh"] { std::fs::write(d.join(f), "x").unwrap(); }
        std::fs::File::open(d.join("old.html")).unwrap().set_modified(UNIX_EPOCH + Duration::from_secs(1000)).unwrap();
        let since = std::time::SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs_f64() * 1000.0 - 500.0;
        let m = made("好了，见 `page.html`、old.html 和 none.pdf", &["cd sub && cat > a.rs <<E; touch 图.png".into(), format!("ls {}/page.html", d.display())], &d, since);
        let names = |v: &[(PathBuf, u64)]| v.iter().map(|p| p.0.strip_prefix(&d).unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>();
        assert_eq!((names(&m.shown), names(&m.rest)), (vec!["page.html".to_owned(), "sub/图.png".to_owned()], vec!["sub/a.rs".to_owned()]));
        assert!(made("page.html", &[], &d, 0.0).is_empty());
        // What would run isn't opened.
        assert!(!runs(&d.join("page.html")) && !runs(&d.join("run.sh")) && !runs(&d) && !runs(&d.join("none")));
        std::fs::set_permissions(d.join("run.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
        for (f, b) in [("a.desktop", &b"x"[..]), ("b.html", b"\x7fELF"), ("c.txt", b"[Desktop Entry]\n")] { std::fs::write(d.join(f), b).unwrap(); assert!(runs(&d.join(f)), "{f}"); }
        assert!(runs(&d.join("run.sh")));
        std::fs::remove_dir_all(d.parent().unwrap()).unwrap();
    }
    #[test]
    fn sizes_are_short() { assert_eq!([size(12), size(1234), size(5_600_000)], ["12 B", "1.2 KB", "5.6 MB"]); }
}
