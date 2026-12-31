//! Which program does the work, and where that keeps what's its own. It's `mi`, and was called `litemiyu` before. Nothing of its folder is ever changed here.

use std::ffi::OsString;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::words::tr;

/// What the setting says if nobody has chosen a program.
pub const AUTO: &str = "auto";
/// So long one of that name has to say what it is.
const LIMIT: Duration = Duration::from_secs(2);

/// Every place that a program of this name could be started from, the first one first. What was put there by hand isn't found by programs that the desktop starts, on some systems.
fn places(name: &str, path: Option<OsString>, home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![];
    for d in path.iter().flat_map(std::env::split_paths).filter(|d| d.is_absolute()).chain([home.join(".local/bin")]) {
        let p = d.join(name);
        if qingqi::is_executable(&p) && !v.contains(&p) { v.push(p); }
    }
    v
}
/// The program to start if nobody has chosen one. Others have a program called `mi` too, so each is asked what it is. That can take as long as [`LIMIT`], so it's not for the window's own thread.
pub fn find() -> Result<String, String> { found(std::env::var_os("PATH"), &qingqi::home(), LIMIT) }
fn found(path: Option<OsString>, home: &Path, limit: Duration) -> Result<String, String> {
    let all = places("mi", path.clone(), home);
    // The same one may be in several places.
    let mut asked: Vec<PathBuf> = vec![];
    for p in &all {
        let real = p.canonicalize().unwrap_or(p.clone());
        if asked.contains(&real) { continue; }
        if is_mi(p, limit) { return Ok(p.to_string_lossy().into_owned()); }
        asked.push(real);
    }
    if let Some(p) = places("litemiyu", path, home).first() { return Ok(p.to_string_lossy().into_owned()); }
    Err(match all.first() { Some(p) => tr!("未找到 mi，{} 是其他程序", p.display()), None => tr!("未找到程序 {}", "mi") })
}
/// Whether this says that it's the one. It gets no window to open, no folder to write in, and no more time than this.
fn is_mi(p: &Path, limit: Duration) -> bool {
    let end = Instant::now() + limit;
    let c = Command::new(p).arg("--version").current_dir("/").env_remove("WAYLAND_DISPLAY").env_remove("DISPLAY").process_group(0).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn();
    let Ok(mut c) = c else { return false };
    let (mut o, mut said, mut b) = (c.stdout.take().unwrap(), vec![], [0u8; 256]);
    // Only the first line counts, and that's short.
    while said.len() < b.len() && !said.contains(&b'\n') {
        let mut f = libc::pollfd { fd: o.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
        // SAFETY: one that's there, as said.
        match unsafe { libc::poll(&mut f, 1, left) } { 0 => break, n if n < 0 => { if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break; } continue; } _ => {} }
        match o.read(&mut b) { Ok(n) if n > 0 => said.extend(&b[..n]), _ => break }
    }
    // It has said what it had to say. Nobody has waited for it yet, so the number is still its own, and that of all it has started.
    // SAFETY: only sends a signal.
    unsafe { libc::kill(-(c.id() as i32), libc::SIGKILL); }
    c.wait().ok();
    String::from_utf8_lossy(&said).lines().next().and_then(|l| l.strip_prefix("mi ")).is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
}

/// The one that runs is from before it was called `mi`, and has its folder where that was.
static OLD: AtomicBool = AtomicBool::new(false);
/// What the program that runs calls itself. This is only about where its files are: what it can do it says by itself.
pub fn is_called(name: &str) { OLD.store(name == "litemiyu", Ordering::Relaxed); }
/// Where it keeps everything of its own.
pub fn home() -> PathBuf { at(OLD.load(Ordering::Relaxed), |k| std::env::var_os(k), &qingqi::home()) }
/// As it finds that itself: the folder it's told, by the new name of the variable or else by the old one, or the usual one. It looks nowhere else, even if there's only the old folder.
fn at(old: bool, var: impl Fn(&str) -> Option<OsString>, home: &Path) -> PathBuf {
    let told = if old { var("LITEMIYU_HOME") } else { var("MI_AGENT_HOME").or_else(|| var("LITEMIYU_HOME")) };
    told.map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| home.join(if old { ".litemiyu" } else { ".mi-agent" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A folder with programs in it, by where they are and what they do.
    struct Tmp(PathBuf);
    impl Drop for Tmp { fn drop(&mut self) { std::fs::remove_dir_all(&self.0).ok(); } }
    fn tmp(name: &str, all: &[(&str, &str)]) -> Tmp {
        let d = std::env::temp_dir().join(format!("lmd-agent-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        for (p, does) in all {
            let p = d.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, format!("#!/bin/sh\n{does}\n")).unwrap();
            std::fs::set_permissions(&p, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        }
        Tmp(d)
    }
    impl Tmp {
        fn find(&self) -> Result<String, String> { let d = &self.0; found(Some(std::env::join_paths([d.join("a"), d.join("b")]).unwrap()), &d.join("home"), Duration::from_millis(700)).map(|p| p.strip_prefix(&format!("{}/", d.display())).unwrap().into()).map_err(|e| e.replace(&d.display().to_string(), "")) }
    }
    const MI: &str = "[ \"$1\" = --version ] && echo mi 2027.1.1";
    #[test]
    fn mi_comes_first_and_then_its_old_name() {
        assert_eq!(tmp("both", &[("a/litemiyu", MI), ("b/mi", MI)]).find().unwrap(), "b/mi");
        assert_eq!(tmp("old", &[("b/litemiyu", "echo litemiyu 2026.12.3"), ("home/.local/bin/litemiyu", "")]).find().unwrap(), "b/litemiyu");
        assert_eq!(tmp("hand", &[("home/.local/bin/mi", MI), ("b/litemiyu", "")]).find().unwrap(), "home/.local/bin/mi");
        assert_eq!(tmp("none", &[("a/other", MI)]).find().unwrap_err(), "未找到程序 mi");
    }
    #[test]
    fn a_program_of_somebody_else_is_not_taken_for_it() {
        for (n, does) in [("says", "echo mi: unknown option"), ("version", "echo 'mi version 2'"), ("name", "echo mimi 1.2"), ("quiet", "exit 0"), ("fails", "exit 3"), ("second", "echo; echo mi 1.0"), ("err", "echo mi 1.0 >&2"), ("much", "yes mi")] {
            assert_eq!(tmp(n, &[("a/mi", does), ("b/litemiyu", "")]).find().unwrap(), "b/litemiyu", "{n}");
        }
        // Behind it is the right one.
        assert_eq!(tmp("behind", &[("a/mi", "echo Micro 3"), ("b/mi", MI)]).find().unwrap(), "b/mi");
        assert_eq!(tmp("alone", &[("a/mi", "echo Micro 3")]).find().unwrap_err(), "未找到 mi，/a/mi 是其他程序");
        // One that can't be run at all.
        let d = tmp("file", &[("a/mi", ""), ("b/litemiyu", "")]);
        std::fs::write(d.0.join("a/mi"), [0u8; 9]).unwrap();
        assert_eq!(d.find().unwrap(), "b/litemiyu");
    }
    #[test]
    fn one_that_never_answers_is_ended_with_all_it_started() {
        let d = tmp("hangs", &[("a/mi", "sleep 61 & echo $$ $! > \"$(dirname \"$0\")/pids\"; wait"), ("b/litemiyu", "")]);
        let t = Instant::now();
        assert_eq!(d.find().unwrap(), "b/litemiyu");
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        let pids = std::fs::read_to_string(d.0.join("a/pids")).unwrap();
        // Whoever is left without a parent may be there for a moment, but does nothing any more.
        let works = |p: &str| std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| !s.rsplit(')').next().unwrap().trim().starts_with(['Z', 'X']));
        for _ in 0..100 { if !pids.split_whitespace().any(works) { return; } std::thread::sleep(Duration::from_millis(10)); }
        panic!("still there: {pids}");
    }
    #[test]
    fn its_folder_is_where_it_looks_itself() {
        let of = |old: bool, vars: &[(&str, &str)]| at(old, |k| vars.iter().find(|v| v.0 == k).map(|v| v.1.into()), Path::new("/h")).to_string_lossy().into_owned();
        // Whether the folders are there makes no difference to it.
        assert_eq!(of(false, &[]), "/h/.mi-agent");
        assert_eq!(of(false, &[("LITEMIYU_HOME", "/old")]), "/old");
        assert_eq!(of(false, &[("LITEMIYU_HOME", "/old"), ("MI_AGENT_HOME", "/new")]), "/new");
        assert_eq!([of(false, &[("MI_AGENT_HOME", "new")]), of(false, &[("LITEMIYU_HOME", "")])], ["/h/.mi-agent", "/h/.mi-agent"]);
        // With both names the old one counts for nothing, even if the new one is empty.
        assert_eq!(of(false, &[("LITEMIYU_HOME", "/old"), ("MI_AGENT_HOME", "")]), "/h/.mi-agent");
        // The program from before knows only its own name.
        assert_eq!([of(true, &[]), of(true, &[("MI_AGENT_HOME", "/new")]), of(true, &[("MI_AGENT_HOME", "/new"), ("LITEMIYU_HOME", "/old")])], ["/h/.litemiyu", "/h/.litemiyu", "/old"]);
    }
}
