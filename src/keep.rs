//! What this program remembers itself: projects, sessions on top and unread ones, and how its window is set up. mi knows nothing of it.

use std::path::{Path, PathBuf};

use crate::look::Shade;
use crate::words::tr;

/// How git is shown and used, as chosen among the settings.
#[derive(Clone, PartialEq, Debug)]
pub struct Keep { pub side: bool, /** So is what's at the right. */ pub panel: bool, /** How wide what's at the left is, if that was changed, and what's at the right as it was written before that was a share: it becomes one as soon as the window has a size. */ pub wide: (Option<u16>, Option<u16>), /** How much of the window, without what's at the left, the right gets by the ten thousand, if that was changed: for all that's there, and for the browser page. */ pub share: (Option<u16>, Option<u16>), /** How much of the page about the repository its history gets, by the thousand, if that was changed. */ pub log: Option<u16>, /** That's of every branch. */ pub every: bool, /** With nothing prepared, a commit takes everything without asking. */ pub takes: bool, /** Another look than the settings say, chosen with the button. */ pub shade: Option<Shade>, /** Where the last new session was. */ pub dir: String, pub projects: Vec<String>, /** Those of them whose sessions are shown. */ pub open: Vec<String>, pub pins: Vec<String>, pub unread: Vec<String>, /** Directories that sessions were begun in, the last one first. */ pub dirs: Vec<String> }
impl Default for Keep { fn default() -> Self { Keep { side: true, panel: false, wide: (None, None), share: (None, None), log: None, every: true, takes: false, shade: None, dir: String::new(), projects: vec![], open: vec![], pins: vec![], unread: vec![], dirs: vec![] } } }

/// So many sessions are remembered that aren't there.
const LOST: usize = 100;

/// One value per line. Paths can hold anything but a line break, and one with that isn't remembered.
impl Keep {
    pub fn read(s: &str) -> Self {
        let mut k = Keep::default();
        for l in s.lines() {
            let Some((a, b)) = l.split_once(' ') else { continue };
            let list = match a { "project" => &mut k.projects, "open" => &mut k.open, "pin" => &mut k.pins, "unread" => &mut k.unread, "recent" => &mut k.dirs, "side" => { k.side = b != "no"; continue } "panel" => { k.panel = b == "yes"; continue } "side-width" => { k.wide.0 = b.parse().ok(); continue } "panel-width" => { k.wide.1 = b.parse().ok(); continue } "panel-share" => { k.share.0 = b.parse().ok(); continue } "browser-share" => { k.share.1 = b.parse().ok(); continue } "git-log" => { k.log = b.parse().ok(); continue } "git-log-all" => { k.every = b != "no"; continue } "git-stage-all" => { k.takes = b == "yes"; continue } "dir" => { k.dir = b.into(); continue } "colors" => { k.shade = Shade::ALL.iter().find(|s| s.1 == b).map(|s| s.0); continue } _ => continue };
            if !b.is_empty() && !list.iter().any(|o| o == b) { list.push(b.into()); }
        }
        k
    }
    pub fn text(&self) -> String {
        let yes = |b: bool| if b { "yes" } else { "no" };
        let mut s = format!("side {}\npanel {}\n", yes(self.side), yes(self.panel));
        let mut put = |k: &str, v: &str| if !v.is_empty() && !v.contains('\n') { s += &format!("{k} {v}\n"); };
        put("dir", &self.dir);
        for (k, v) in [("side-width", self.wide.0), ("panel-width", self.wide.1), ("panel-share", self.share.0), ("browser-share", self.share.1), ("git-log", self.log)] { if let Some(v) = v { put(k, &v.to_string()); } }
        if let Some(c) = self.shade { put("colors", c.name()); }
        if !self.every { put("git-log-all", "no"); }
        if self.takes { put("git-stage-all", "yes"); }
        for (k, v) in [("project", &self.projects), ("open", &self.open), ("pin", &self.pins), ("unread", &self.unread), ("recent", &self.dirs)] { for v in v { put(k, v); } }
        s
    }
    pub fn load(p: &Path) -> Self { std::fs::read_to_string(p).map(|s| Keep::read(&s)).unwrap_or_default() }
    /// All at once, so that nobody ever finds half of it.
    pub fn save(&self, p: &Path) -> std::io::Result<()> {
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        let new = p.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&new, self.text())?;
        std::fs::rename(&new, p).inspect_err(|_| { std::fs::remove_file(&new).ok(); })
    }
    /// Saves what has changed here since `was`, and takes in what another window has saved meanwhile.
    pub fn share(&mut self, was: &Keep, p: &Path) -> std::io::Result<()> {
        if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
        let lock = std::fs::File::create(p.with_extension("lock"))?;
        // Let go of when the file is closed. Nobody holds it for longer than this takes.
        unsafe { libc::flock(std::os::fd::AsRawFd::as_raw_fd(&lock), libc::LOCK_EX); }
        if p.exists() { self.join(was, Keep::load(p)); }
        self.save(p)
    }
    /// What's here, with what someone else has made of `was` too.
    fn join(&mut self, was: &Keep, o: Keep) {
        if o == *was { return; }
        if self.side == was.side { self.side = o.side; }
        if self.panel == was.panel { self.panel = o.panel; }
        if self.wide.0 == was.wide.0 { self.wide.0 = o.wide.0; }
        if self.wide.1 == was.wide.1 { self.wide.1 = o.wide.1; }
        if self.share.0 == was.share.0 { self.share.0 = o.share.0; }
        if self.share.1 == was.share.1 { self.share.1 = o.share.1; }
        if self.shade == was.shade { self.shade = o.shade; }
        if self.log == was.log { self.log = o.log; }
        if self.every == was.every { self.every = o.every; }
        if self.takes == was.takes { self.takes = o.takes; }
        if self.dir == was.dir { self.dir = o.dir; }
        for (v, was, o) in [(&mut self.projects, &was.projects, o.projects), (&mut self.open, &was.open, o.open), (&mut self.pins, &was.pins, o.pins), (&mut self.unread, &was.unread, o.unread), (&mut self.dirs, &was.dirs, o.dirs)] {
            v.retain(|s| o.contains(s) || !was.contains(s));
            for s in o { if !v.contains(&s) && !was.contains(&s) { v.push(s); } }
        }
        self.dirs.truncate(8);
    }
    pub fn used(&mut self, dir: &str) { self.dir = dir.into(); self.dirs.retain(|d| d != dir); self.dirs.insert(0, dir.into()); self.dirs.truncate(8); }
    /// All sessions are listed. One that isn't among them may be there again later, as when mi's folder is only being moved. Only when there are too many of those the oldest are forgotten.
    pub fn listed(&mut self, is: impl Fn(&str) -> bool) {
        for v in [&mut self.pins, &mut self.unread] {
            let mut more = v.iter().filter(|p| !is(p)).count().saturating_sub(LOST);
            v.retain(|p| is(p) || { let stays = more == 0; more = more.saturating_sub(1); stays });
        }
    }
    /// This one has been deleted.
    pub fn known(&mut self, is: impl Fn(&str) -> bool) { self.pins.retain(|p| is(p)); self.unread.retain(|p| is(p)); }
}
pub fn toggle(v: &mut Vec<String>, s: &str) -> bool { if let Some(i) = v.iter().position(|o| o == s) { v.remove(i); false } else { v.push(s.into()); true } }
pub fn file() -> PathBuf { crate::own::state().join("state") }
pub fn settings() -> PathBuf { crate::own::config().join("settings.conf") }

/// The home folder is written as `~`.
pub fn short(dir: &str) -> String { let h = qingqi::home(); let h = h.to_string_lossy(); match dir.strip_prefix(&*h) { Some("") => "~".into(), Some(r) if r.starts_with('/') && h.len() > 1 => format!("~{r}"), _ => dir.into() } }
/// What a folder is called.
pub fn name(dir: &str) -> String { if dir == qingqi::home().to_string_lossy() { return tr("主目录").into(); } dir.trim_end_matches('/').rsplit('/').next().filter(|s| !s.is_empty()).unwrap_or("/").into() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn comes_back_as_it_was() {
        let mut k = Keep { side: false, wide: (Some(260), None), share: (Some(3512), Some(6000)), log: Some(300), every: false, takes: true, shade: Some(Shade::Light), projects: vec!["/a b/c".into(), "/d".into()], pins: vec!["1".into(), "2".into()], unread: vec!["2".into()], ..Keep::default() };
        k.used("/x"); k.used("/y"); k.used("/x");
        assert_eq!((Keep::read(&k.text()), k.dirs.join(","), k.dir.as_str()), (k.clone(), "/x,/y".into(), "/x"));
        k.known(|p| p == "1");
        assert_eq!((k.pins.len(), k.unread.len()), (1, 0));
        // None is forgotten because there's no session at all right now.
        k.listed(|_| false);
        assert_eq!(k.pins, ["1"]);
        k.unread = (0..150).map(|n| n.to_string()).collect();
        k.listed(|p| p == "0");
        assert_eq!((k.unread.len(), &*k.unread[0], &*k.unread[1]), (101, "0", "50"));
        k.unread.clear();
        assert!(toggle(&mut k.pins, "3") && !toggle(&mut k.pins, "3"));
        // Whatever is in the file, it's read.
        assert_eq!(Keep::read("side no\n\nproject\nproject \nfoo bar\nproject /a\nproject /a\ncolors pink"), Keep { side: false, projects: vec!["/a".into()], ..Keep::default() });
        k.projects.push("/bad\npin x".into());
        assert_eq!(Keep::read(&k.text()).projects.len(), 2);
    }
    #[test]
    fn two_windows_share_it() {
        let v = |s: &[&str]| s.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let was = Keep { projects: v(&["/a", "/b"]), pins: v(&["1"]), ..Keep::default() };
        let (mut a, mut b) = (was.clone(), was.clone());
        a.projects = v(&["/b", "/c"]);
        b.projects = v(&["/a", "/b", "/d"]);
        (b.side, b.pins) = (false, vec![]);
        // Each has changed another of the two shares.
        (a.share.0, b.share.1) = (Some(3000), Some(6000));
        a.join(&was, b);
        assert_eq!((a.projects, a.side, a.pins, a.share), (v(&["/b", "/c", "/d"]), false, vec![], (Some(3000), Some(6000))));
    }
    #[test]
    fn saved_in_one_go() {
        let d = std::env::temp_dir().join(format!("lmd-keep-{}", std::process::id()));
        let p = d.join("a/state");
        Keep::default().save(&p).unwrap();
        assert_eq!(Keep::load(&p), Keep::default());
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
        std::fs::remove_dir_all(d).unwrap();
        assert_eq!(Keep::load(&p), Keep::default());
    }
    #[test]
    fn folders_have_short_names() { let h = qingqi::home(); let h = h.to_string_lossy(); assert_eq!([short(&h), short(&format!("{h}/a")), short("/usr"), short(&format!("{h}x/a"))], ["~".into(), "~/a".into(), "/usr".into(), format!("{h}x/a")]); assert_eq!([name("/a/b/"), name("/")], ["b", "/"]); }
}
