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
/// What people see it called. `mi` is the program in the terminal.
pub const SHOWN: &str = "mi agent";
pub const WAS: &str = "litemiyu-desktop";
/// So long another window that does the same is waited for.
const LIMIT: Duration = Duration::from_secs(1);

fn state_dir() -> PathBuf { std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(|| qingqi::home().join(".local/state")) }
/// Where the folders of all programs are.
fn bases() -> [PathBuf; 3] { [qingqi::config_dir(), qingqi::data_dir(), state_dir()] }
/// What this program has made in its folder for caches. Whatever else is there belongs to somebody else and stays, so that folder isn't taken over as a whole.
const CACHED: [&str; 5] = ["turns", "pictures", "cards", "interface", "titlebar"];
/// The folder in there. It's the old one if that couldn't be taken over.
fn within(base: &Path) -> PathBuf { let (new, old) = (base.join(NAME), base.join(WAS)); if !new.exists() && old.is_dir() { old } else { new } }
/// They stay what they are for as long as the program runs.
fn dir(n: usize) -> PathBuf { static ALL: OnceLock<[PathBuf; 3]> = OnceLock::new(); ALL.get_or_init(|| bases().map(|b| within(&b)))[n].clone() }
pub fn config() -> PathBuf { dir(0) }
pub fn data() -> PathBuf { dir(1) }
pub fn state() -> PathBuf { dir(2) }
pub fn cache() -> PathBuf { qingqi::cache_dir().join(NAME) }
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
pub fn take_over() -> Vec<Kept> {
    bases().iter().map(|b| Pair::folder(b)).chain(Pair::cached(&qingqi::cache_dir())).filter_map(|p| p.take(swap, LIMIT).err().map(|why| Kept { at: p.old, why: why.to_string() })).collect()
}

/// Something by its new name and by its old one, and what a link says that leads to either. Such a link is right in both places.
struct Pair { new: PathBuf, old: PathBuf, to_new: PathBuf, to_old: PathBuf, /** Only a folder is taken over. */ folder: bool }
impl Pair {
    fn folder(base: &Path) -> Pair { Pair { new: base.join(NAME), old: base.join(WAS), to_new: NAME.into(), to_old: WAS.into(), folder: true } }
    fn cached(base: &Path) -> Vec<Pair> { CACHED.iter().map(|n| { let (new, old) = (base.join(NAME).join(n), base.join(WAS).join(n)); Pair { to_new: new.clone(), to_old: old.clone(), new, old, folder: false } }).collect() }
    fn leads(&self, to: &Path) -> bool { std::fs::read_link(&self.new).is_ok_and(|t| t == *to) }
    /// Whether the new name leads to itself: that's only so while the two are being exchanged, or if that was broken off.
    fn is_loop(&self) -> bool { self.leads(&self.to_new) }
    fn is_there(&self) -> bool { self.new.symlink_metadata().is_ok() && !self.is_loop() }
    fn was(&self) -> bool { if self.folder { self.old.is_dir() } else { self.old.exists() } }
    /// `swap` exchanges two names at once, so that there's no moment without either, whoever looks and whenever this ends, and a program that still runs by the old name goes on with the same files.
    fn take(&self, swap: impl Fn(&Path, &Path) -> io::Result<()>, limit: Duration) -> io::Result<()> {
        if !self.was() {
            // There's nothing the new name could still become or lead to, and with such a link nothing could be put there.
            if self.is_loop() || self.leads(&self.to_old) { std::fs::remove_file(&self.new)?; }
            return Ok(());
        }
        if self.is_there() { return Ok(()); }
        let base = self.new.parent().unwrap();
        std::fs::create_dir_all(base)?;
        let lock = std::fs::File::open(base)?;
        let end = Instant::now() + limit;
        // SAFETY: it's open. It's let go of when it's closed.
        while unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            let e = io::Error::last_os_error();
            // Only somebody else who has it lets go of it again. Some disks have no locks at all.
            if !waits(&e) { return Err(e); }
            if Instant::now() > end { return Err(io::ErrorKind::TimedOut.into()); }
            std::thread::sleep(Duration::from_millis(2));
        }
        // Another window may have done it by now.
        if self.is_there() { return Ok(()); }
        let moved = if self.old.symlink_metadata()?.is_symlink() {
            // The user has put it elsewhere, and that stays so.
            Err(io::Error::other(tr("旧目录是链接")))
        } else {
            if !self.is_loop() { symlink(&self.to_new, &self.new)?; }
            swap(&self.new, &self.old)
        };
        // It stays where it is then, and the new name leads there.
        moved.or_else(|e| { if self.is_loop() { std::fs::remove_file(&self.new)?; } symlink(&self.to_old, &self.new)?; Err(e) })
    }
}
fn waits(e: &io::Error) -> bool { e.kind() == io::ErrorKind::WouldBlock }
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
        fn take(&self) -> io::Result<()> { Pair::folder(&self.0).take(swap, Duration::from_millis(50)) }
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
        Pair::folder(&t.0.join("missing")).take(swap, LIMIT).unwrap();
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
            assert!(Pair::folder(&t.0).take(|_, _| Err(io::Error::from_raw_os_error(no)), LIMIT).is_err());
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
            let all: Vec<_> = (0..8).map(|_| { let d = t.0.clone(); std::thread::spawn(move || { Pair::folder(&d).take(swap, Duration::from_secs(9)).unwrap(); fs::read_to_string(within(&d).join("browser/Cookies")).unwrap() }) }).collect();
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
        let seen = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let (d, s, n) = (t.0.join(WAS), stop.clone(), seen.clone());
        let looks = std::thread::spawn(move || { while !s.load(std::sync::atomic::Ordering::Relaxed) { fs::write(d.join("state"), "x").unwrap(); assert!(d.join("browser/Cookies").exists()); n.fetch_add(1, std::sync::atomic::Ordering::Relaxed); } });
        // It looks before and after, however long it takes to get its turn.
        let again = || { let was = seen.load(std::sync::atomic::Ordering::Relaxed); while !looks.is_finished() && seen.load(std::sync::atomic::Ordering::Relaxed) < was + 2 { std::thread::sleep(Duration::from_millis(1)); } };
        again();
        t.take().unwrap();
        again();
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
        looks.join().unwrap();
        f.write_all(b"b").unwrap();
        assert_eq!(fs::read_to_string(t.0.join(NAME).join("log")).unwrap(), "ab");
    }
    #[test]
    fn a_link_to_an_old_folder_that_is_gone_goes_too() {
        // As when the old one couldn't be moved, and the user has deleted it since.
        for old in [None, Some("gone")] {
            let t = tmp("dead");
            fs::remove_dir_all(t.0.join(WAS)).unwrap();
            if let Some(o) = old { symlink(o, t.0.join(WAS)).unwrap(); }
            symlink(WAS, t.0.join(NAME)).unwrap();
            t.take().unwrap();
            fs::create_dir_all(within(&t.0)).unwrap();
            assert!(t.0.join(NAME).is_dir());
        }
        // One that leads anywhere else is the user's.
        let t = tmp("dead-else");
        fs::remove_dir_all(t.0.join(WAS)).unwrap();
        symlink("elsewhere", t.0.join(NAME)).unwrap();
        t.take().unwrap();
        assert_eq!(t.link(NAME).unwrap(), "elsewhere");
    }
    #[test]
    fn only_who_holds_a_lock_is_waited_for() { assert_eq!([libc::EWOULDBLOCK, libc::ENOLCK, libc::EOPNOTSUPP, libc::EBADF].map(|n| waits(&io::Error::from_raw_os_error(n))), [true, false, false, false]); }
    #[test]
    fn of_the_cache_only_what_is_our_own_is_taken() {
        let t = tmp("cache");
        let (new, old) = (t.0.join(NAME), t.0.join(WAS));
        for d in ["turns", "pictures", "cards", "somebody/target"] { fs::create_dir_all(old.join(d)).unwrap(); fs::write(old.join(d).join("x"), d).unwrap(); }
        for f in ["interface", "notes.txt"] { fs::write(old.join(f), f).unwrap(); }
        // The toolkit may have been there before.
        fs::create_dir(&new).unwrap();
        fs::write(new.join("interface"), "newer").unwrap();
        for _ in 0..2 { for p in Pair::cached(&t.0) { p.take(swap, LIMIT).unwrap(); } }
        assert!(!old.is_symlink() && ["somebody", "notes.txt", "browser", "interface"].iter().all(|n| !old.join(n).is_symlink() && old.join(n).exists()));
        let mut all: Vec<_> = fs::read_dir(&new).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        all.sort();
        assert_eq!(all, ["cards", "interface", "pictures", "turns"]);
        for d in ["turns", "pictures", "cards"] { assert!(!new.join(d).is_symlink() && old.join(d).is_symlink()); assert_eq!([&new, &old].map(|p| fs::read_to_string(p.join(d).join("x")).unwrap()), [d, d]); }
        assert_eq!([&new, &old].map(|p| fs::read_to_string(p.join("interface")).unwrap()), ["newer", "interface"]);
        // Where it can't be exchanged, it's used where it is. Broken off, it goes on.
        let t = tmp("cache-stays");
        for n in ["turns", "cards"] { fs::create_dir(t.0.join(WAS).join(n)).unwrap(); fs::write(t.0.join(WAS).join(n).join("x"), n).unwrap(); }
        let all = Pair::cached(&t.0);
        assert!(all[0].take(|_, _| Err(io::Error::from_raw_os_error(libc::EXDEV)), LIMIT).is_err());
        symlink(&all[2].to_new, &all[2].new).unwrap();
        for p in &all { p.take(swap, LIMIT).unwrap(); }
        assert!(all[0].new.is_symlink() && !all[2].new.is_symlink() && all[2].old.is_symlink());
        for (i, n) in [(0, "turns"), (2, "cards")] { assert_eq!(fs::read_to_string(all[i].new.join("x")).unwrap(), n); }
        // With nothing of ours there not even a folder is made.
        let t = tmp("cache-none");
        for p in Pair::cached(&t.0) { p.take(swap, LIMIT).unwrap(); }
        assert!(!t.0.join(NAME).exists());
    }
    #[test]
    fn variables_by_the_old_name() { assert_eq!(["LITEMIYU_DESKTOP_CPU", "LITEMIYU_HOME", "LITEMIYU_DESKTOP_", "MI_AGENT_DESKTOP_CPU"].map(renamed), [Some("MI_AGENT_DESKTOP_CPU".to_owned()), None, None, None]); }
    #[test]
    fn both_names_of_a_folder() { assert_eq!(by_both(Path::new("/c/mi-agent-desktop")), ["/c/mi-agent-desktop", "/c/litemiyu-desktop"].map(PathBuf::from)); }
}
