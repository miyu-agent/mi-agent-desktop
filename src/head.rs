//! Which branch a folder is on. That's read from git's own files; git itself is only asked whether anything has changed.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::words::tr;

/// A branch, or the beginning of a commit's name if none is checked out. `doing` is what has been begun and isn't over.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Head { pub name: String, pub loose: bool, pub doing: Option<&'static str>, /** Something isn't committed. */ pub dirty: bool }
impl Head {
    pub fn text(&self) -> String { format!("{}{}{}", self.name, if self.dirty { "*" } else { "" }, self.doing.map_or(String::new(), |d| format!(" · {d}"))) }
    /// All there is to say about it.
    pub fn about(&self) -> String {
        let mut v = vec![if self.loose { tr!("HEAD 在提交 {}，不在分支上", self.name) } else { tr!("分支 {}", self.name) }];
        if let Some(d) = self.doing { v.push(tr!("正在 {}", d)); }
        if self.dirty { v.push(tr("有未提交的改动").into()); }
        v.join(tr("，"))
    }
}
fn word(p: &Path) -> Option<String> { let s = std::fs::read_to_string(p).ok()?; Some(s.trim().to_owned()).filter(|s| !s.is_empty()) }
/// Where git keeps what it knows of this folder: also of one inside, and of another worktree.
fn place(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find_map(|d| {
        let g = d.join(".git");
        if g.join("HEAD").is_file() { return Some(g); }
        let to = word(&g)?;
        let to = d.join(to.strip_prefix("gitdir:")?.trim());
        to.join("HEAD").is_file().then_some(to)
    })
}
pub fn read(dir: &Path) -> Option<Head> {
    let g = place(dir)?;
    let is = |n: &str| g.join(n).exists();
    let branch = |s: &str| s.strip_prefix("refs/heads/").unwrap_or(s).to_owned();
    let head = word(&g.join("HEAD"))?;
    let doing = if is("rebase-merge") || is("rebase-apply/rebasing") { Some("rebase") } else if is("rebase-apply") { Some("am") } else if is("MERGE_HEAD") { Some("merge") } else if is("CHERRY_PICK_HEAD") { Some("cherry-pick") } else if is("REVERT_HEAD") { Some("revert") } else if is("BISECT_LOG") { Some("bisect") } else { None };
    // While it's rebased, the branch isn't checked out, but it's what this is about.
    let moved = ["rebase-merge/head-name", "rebase-apply/head-name"].iter().find_map(|n| word(&g.join(n))).filter(|n| n.starts_with("refs/heads/"));
    let (name, loose) = match (head.strip_prefix("ref:"), moved) { (Some(r), _) => (branch(r.trim()), false), (None, Some(n)) => (branch(&n), false), (None, None) => (head.chars().take(7).collect(), true) };
    Some(Head { name, loose, doing, dirty: is_dirty(dir) })
}
fn is_dirty(dir: &Path) -> bool {
    let mut c = Command::new("timeout");
    // None of the programs that the repository itself names are run for that, nothing is written, and nothing is got from elsewhere: which files have another name now is of no use here, and takes what's in them.
    c.args(["10", "git", "--no-optional-locks", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "status", "--porcelain", "--no-renames", "--ignore-submodules=dirty"]).current_dir(dir).stdin(Stdio::null()).stderr(Stdio::null());
    crate::git::alone(&mut c);
    c.env("GIT_NO_LAZY_FETCH", "1");
    crate::git::still(&mut c, dir);
    c.output().is_ok_and(|o| o.status.success() && !o.stdout.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sh(d: &Path, s: &str) { let o = Command::new("sh").args(["-ec", s]).current_dir(d).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b").env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b").output().unwrap(); assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); }
    #[test]
    fn where_a_folder_is() {
        let d = std::env::temp_dir().join(format!("lmd-head-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a/sub/deep")).unwrap();
        assert_eq!(read(&d), None);
        let a = d.join("a");
        sh(&a, "git init -q -b main .");
        let text = |p: &Path| read(p).map(|h| h.text()).unwrap_or_default();
        assert_eq!(text(&a), "main");
        sh(&a, "echo 1 > x; git add x; git commit -qm 1; git checkout -qb 功能/一; echo 2 > x");
        assert_eq!((text(&a), text(&a.join("sub/deep")).as_str()), ("功能/一*".into(), "功能/一*"));
        sh(&a, "git commit -qam 2; git checkout -q main; echo 3 > x; git commit -qam 3; git worktree add -q ../b 功能/一");
        assert_eq!((text(&a), text(&d.join("b"))), ("main".into(), "功能/一".into()));
        sh(&d.join("b"), "git rebase main >/dev/null 2>&1 || true");
        assert_eq!(text(&d.join("b")), "功能/一* · rebase");
        sh(&d.join("b"), "git rebase --abort; git merge main >/dev/null 2>&1 || true");
        assert_eq!(text(&d.join("b")), "功能/一* · merge");
        sh(&a, "git checkout -q --detach");
        let h = read(&a).unwrap();
        assert!(h.loose && h.name.len() == 7 && h.about().starts_with("HEAD 在提交 "));
        std::fs::remove_dir_all(d).unwrap();
    }
}
