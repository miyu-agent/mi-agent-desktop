//! This program's own folders, and how they came by their name. It was called `litemiyu-desktop` before, and what it kept then is taken over: settings, drafts, and where the user is logged in.

use std::ffi::CString;
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use crate::words::tr;

pub const NAME: &str = "mi-agent-desktop";
pub const WAS: &str = "litemiyu-desktop";
/// So long another window that does the same is waited for.
const LIMIT: Duration = Duration::from_secs(1);

fn state_dir() -> PathBuf { std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| qingqi::home().join(".local/state")) }
/// Where the folders of all programs are.
fn bases() -> [PathBuf; 4] { [qingqi::config_dir(), qingqi::data_dir(), state_dir(), qingqi::cache_dir()] }
/// The folder in there. It's the old one if that couldn't be taken over.
fn within(base: &Path) -> PathBuf { let (new, old) = (base.join(NAME), base.join(WAS)); if !new.exists() && old.is_dir() { old } else { new } }
/// They stay what they are for as long as the program runs.
fn dir(n: usize) -> PathBuf { static ALL: OnceLock<[PathBuf; 4]> = OnceLock::new(); ALL.get_or_init(|| bases().map(|b| within(&b)))[n].clone() }
pub fn config() -> PathBuf { dir(0) }
pub fn data() -> PathBuf { dir(1) }
pub fn state() -> PathBuf { dir(2) }
pub fn cache() -> PathBuf { dir(3) }
/// The same folder by its other name, which is still in what was written down before.
pub fn by_both(p: &Path) -> [PathBuf; 2] { [NAME, WAS].map(|n| p.with_file_name(n)) }

/// What was set for this program by its old name counts too. Only while nothing else runs yet.
pub fn take_vars() {
    for (k, v) in std::env::vars_os() {
        let Some(new) = k.to_str().and_then(renamed) else { continue };
        // SAFETY: there's only this one thread.
        if std::env::var_os(&new).is_none() { unsafe { std::env::set_var(new, v); } }
    }
}
fn renamed(k: &str) -> Option<String> { k.strip_prefix("LITEMIYU_DESKTOP_").filter(|r| !r.is_empty()).map(|r| format!("MI_AGENT_DESKTOP_{r}")) }

/// What went wrong with one of them, and where the files are now.
pub struct Kept { pub at: PathBuf, why: String }
impl Kept { pub fn said(&self) -> String { tr!("旧目录未能改名，继续使用 {}：{}", self.at.display(), self.why) } }
/// Gives the old folders the new name, and leaves a link with the old one. To be done before anything asks where they are.
pub fn take_over() -> Vec<Kept> { bases().iter().filter_map(|b| take(b, swap, LIMIT).err().map(|why| Kept { at: b.join(WAS), why: why.to_string() })).collect() }

/// Whether this leads to itself: such a link is only there while two names are being exchanged, or if that was broken off.
fn is_loop(new: &Path) -> bool { std::fs::read_link(new).is_ok_and(|t| t.as_os_str() == NAME) }
fn is_there(new: &Path) -> bool { new.symlink_metadata().is_ok() && !is_loop(new) }
/// One of them. `swap` exchanges two names at once, so that there's no moment without either, whoever looks and whenever this ends, and a program that still runs by the old name goes on with the same files.
fn take(base: &Path, swap: impl Fn(&Path, &Path) -> io::Result<()>, limit: Duration) -> io::Result<()> {
    let (new, old) = (base.join(NAME), base.join(WAS));
    if is_there(&new) || !old.is_dir() {
        // Without the old one there's nothing it could still become, and nothing could be put there.
        if is_loop(&new) && !old.is_dir() { std::fs::remove_file(&new).ok(); }
        return Ok(());
    }
    let lock = std::fs::File::open(base)?;
    let end = Instant::now() + limit;
    // SAFETY: it's open. It's let go of when it's closed.
    while unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        if Instant::now() > end { return Err(io::ErrorKind::TimedOut.into()); }
        std::thread::sleep(Duration::from_millis(2));
    }
    // Another window may have done it by now.
    if is_there(&new) { return Ok(()); }
    let moved = if old.symlink_metadata()?.is_symlink() {
        // The user has put it elsewhere, and that stays so.
        Err(io::Error::other(tr("旧目录是链接")))
    } else {
        if !is_loop(&new) { symlink(NAME, &new)?; }
        swap(&new, &old)
    };
    // It stays where it is then, and the new name leads there.
    moved.or_else(|e| { if is_loop(&new) { std::fs::remove_file(&new)?; } symlink(WAS, &new)?; Err(e) })
}
fn swap(a: &Path, b: &Path) -> io::Result<()> {
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (a, b) = (c(a)?, c(b)?);
    // SAFETY: both are texts that end with a zero.
    if unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), libc::RENAME_EXCHANGE) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    struct Tmp(PathBuf);
    impl Drop for Tmp { fn drop(&mut self) { fs::set_permissions(&self.0, std::os::unix::fs::PermissionsExt::from_mode(0o700)).ok(); fs::remove_dir_all(&self.0).ok(); } }
    /// With an old folder in it.
    fn tmp(name: &str) -> Tmp {
        let d = std::env::temp_dir().join(format!("lmd-own-{name}-{}", std::process::id()));
        fs::remove_dir_all(&d).ok();
        fs::create_dir_all(d.join(WAS).join("browser")).unwrap();
        fs::write(d.join(WAS).join("browser/Cookies"), "logged in").unwrap();
        Tmp(d)
    }
    impl Tmp {
        fn take(&self) -> io::Result<()> { take(&self.0, swap, Duration::from_millis(50)) }
        /// What's read by this name.
        fn of(&self, name: &str) -> String { fs::read_to_string(self.0.join(name).join("browser/Cookies")).unwrap_or_default() }
        fn link(&self, name: &str) -> Option<String> { fs::read_link(self.0.join(name)).ok().map(|p| p.to_string_lossy().into_owned()) }
        /// The files are there by both names, and which one is the link.
        fn is_whole(&self, link: &str) { assert_eq!((&*self.of(NAME), &*self.of(WAS)), ("logged in", "logged in")); assert_eq!([NAME, WAS].map(|n| self.link(n).is_some()), [NAME, WAS].map(|n| n == link)); assert_eq!(fs::read_dir(&self.0).unwrap().count(), 2); }
    }
    #[test]
    fn the_old_folder_gets_the_new_name_and_leaves_a_link() {
        let t = tmp("moves");
        t.take().unwrap();
        t.is_whole(WAS);
        assert_eq!((t.link(WAS).unwrap(), within(&t.0)), (NAME.into(), t.0.join(NAME)));
        // What the program from before writes comes to the same place, and nothing happens the next time.
        fs::write(t.0.join(WAS).join("state"), "x").unwrap();
        t.take().unwrap();
        assert_eq!(fs::read_to_string(t.0.join(NAME).join("state")).unwrap(), "x");
        // Without anything from before there's nothing to do, not even a folder to make.
        let t = tmp("none");
        fs::remove_dir_all(t.0.join(WAS)).unwrap();
        t.take().unwrap();
        assert_eq!((fs::read_dir(&t.0).unwrap().count(), within(&t.0)), (0, t.0.join(NAME)));
        take(&t.0.join("missing"), swap, LIMIT).unwrap();
    }
    #[test]
    fn a_new_folder_that_is_there_leaves_the_old_one_alone() {
        let t = tmp("both");
        fs::create_dir(t.0.join(NAME)).unwrap();
        t.take().unwrap();
        assert_eq!((t.of(NAME), t.of(WAS), t.link(WAS), within(&t.0)), (String::new(), "logged in".into(), None, t.0.join(NAME)));
    }
    #[test]
    fn a_link_of_the_users_stays() {
        let t = tmp("link");
        fs::rename(t.0.join(WAS), t.0.join("dots")).unwrap();
        symlink("dots", t.0.join(WAS)).unwrap();
        assert!(t.take().is_err());
        assert_eq!((t.link(WAS), t.link(NAME), t.of(NAME)), (Some("dots".into()), Some(WAS.into()), "logged in".into()));
        // It has been said once.
        t.take().unwrap();
        // One that leads nowhere has nothing to take over.
        let t = tmp("dangles");
        fs::remove_dir_all(t.0.join(WAS)).unwrap();
        symlink("gone", t.0.join(WAS)).unwrap();
        t.take().unwrap();
        assert_eq!((t.link(NAME), within(&t.0)), (None, t.0.join(NAME)));
    }
    #[test]
    fn one_that_cannot_be_moved_is_used_where_it_is() {
        // It's the top of another disk, or the disk can't exchange names.
        for no in [libc::EBUSY, libc::EXDEV, libc::EINVAL] {
            let t = tmp(&format!("no{no}"));
            assert!(take(&t.0, |_, _| Err(io::Error::from_raw_os_error(no)), LIMIT).is_err());
            t.is_whole(NAME);
            assert_eq!(within(&t.0), t.0.join(NAME));
            t.take().unwrap();
        }
        // Nothing may be written there. Who may do everything can't be kept from it.
        if unsafe { libc::geteuid() } == 0 { return; }
        let t = tmp("denied");
        fs::set_permissions(&t.0, std::os::unix::fs::PermissionsExt::from_mode(0o500)).unwrap();
        assert!(t.take().is_err());
        assert_eq!((within(&t.0), t.of(WAS)), (t.0.join(WAS), "logged in".into()));
    }
    #[test]
    fn broken_off_it_goes_on_the_next_time() {
        let t = tmp("broken");
        symlink(NAME, t.0.join(NAME)).unwrap();
        // Until then it's still the old one.
        assert_eq!(within(&t.0), t.0.join(WAS));
        t.take().unwrap();
        t.is_whole(WAS);
        // The old one was taken away meanwhile.
        let t = tmp("broken-gone");
        symlink(NAME, t.0.join(NAME)).unwrap();
        fs::remove_dir_all(t.0.join(WAS)).unwrap();
        t.take().unwrap();
        assert_eq!(fs::read_dir(&t.0).unwrap().count(), 0);
        symlink(NAME, t.0.join(NAME)).unwrap();
        symlink("gone", t.0.join(WAS)).unwrap();
        t.take().unwrap();
        assert_eq!((t.link(NAME), t.link(WAS)), (None, Some("gone".into())));
    }
    #[test]
    fn many_windows_at_once_do_it_once() {
        for n in 0..20 {
            let t = tmp(&format!("many{n}"));
            let all: Vec<_> = (0..8).map(|_| { let d = t.0.clone(); std::thread::spawn(move || { take(&d, swap, Duration::from_secs(9)).unwrap(); fs::read_to_string(within(&d).join("browser/Cookies")).unwrap() }) }).collect();
            for a in all { assert_eq!(a.join().unwrap(), "logged in"); }
            t.is_whole(WAS);
        }
        // One that never gets done isn't waited for.
        let t = tmp("held");
        let f = fs::File::open(&t.0).unwrap();
        assert_eq!(unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX) }, 0);
        assert!(t.take().is_err());
        assert_eq!((within(&t.0), t.link(NAME)), (t.0.join(WAS), None));
    }
    #[test]
    fn a_program_that_still_runs_loses_nothing() {
        use std::io::Write;
        let t = tmp("runs");
        let mut f = fs::File::create(t.0.join(WAS).join("log")).unwrap();
        f.write_all(b"a").unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Always there, by the old name, whenever it looks.
        let (d, s) = (t.0.join(WAS), stop.clone());
        let looks = std::thread::spawn(move || { let mut n = 0; while !s.load(std::sync::atomic::Ordering::Relaxed) { fs::write(d.join("state"), "x").unwrap(); assert!(d.join("browser/Cookies").exists()); n += 1; } n });
        std::thread::sleep(Duration::from_millis(5));
        t.take().unwrap();
        std::thread::sleep(Duration::from_millis(5));
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(looks.join().unwrap() > 0);
        f.write_all(b"b").unwrap();
        assert_eq!(fs::read_to_string(t.0.join(NAME).join("log")).unwrap(), "ab");
    }
    #[test]
    fn variables_by_the_old_name() { assert_eq!(["LITEMIYU_DESKTOP_CPU", "LITEMIYU_HOME", "LITEMIYU_DESKTOP_", "MI_AGENT_DESKTOP_CPU"].map(renamed), [Some("MI_AGENT_DESKTOP_CPU".to_owned()), None, None, None]); }
    #[test]
    fn both_names_of_a_folder() { assert_eq!(by_both(Path::new("/c/mi-agent-desktop")), ["/c/mi-agent-desktop", "/c/litemiyu-desktop"].map(PathBuf::from)); }
}
