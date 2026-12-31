//! How files differ, as a text for the page at the right: first what can be read line by line, then pictures side by side, and then a line for each of the others.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::git::{Diff, File, How, real, say, shown};
use crate::pics::{self, Shot};
use crate::words::{tr, tr_as};

/// Where one side of a file is.
#[derive(Clone, PartialEq, Debug)]
pub enum Side { /** It wasn't there, or isn't any more. */ None, /** In the folder, as it is now. */ Here, /** In git, which knows it by this. */ Kept(String) }
/// A file that differs, and where what it was and what it is can be got.
pub struct One { pub file: File, pub was: Side, pub is: Side }
impl One {
    /// `was` and `is` are what git wants before a path for each side, and nothing if it's what's in the folder.
    pub fn of(f: &File, was: &str, is: Option<&str>) -> One {
        let old = f.was.as_ref().unwrap_or(&f.path);
        One { was: if f.how == How::New { Side::None } else { Side::Kept(format!("{was}{old}")) }, is: if f.how == How::Gone { Side::None } else { is.map_or(Side::Here, |i| Side::Kept(format!("{i}{}", f.path))) }, file: f.clone() }
    }
    fn is_picture(&self) -> bool { pics::is_called_so(&self.file.path) }
    /// There are lines to compare. Of a new drawing one wants to see what it looks like.
    fn is_text(&self) -> bool { self.file.how == How::Torn || self.file.lines.is_some_and(|l| l != (0, 0)) && !(self.is_picture() && matches!(self.file.how, How::New | How::Gone)) }
    /// There's something to be seen of how it has changed.
    pub fn shows(f: &File) -> bool { f.lines.is_some_and(|l| l != (0, 0)) || f.how == How::Torn || pics::is_called_so(&f.path) && f.how != How::New && f.lines.is_none() }
}
/// How git is asked.
pub type Ask<'a> = &'a dyn Fn(&[&str], Option<&[u8]>) -> Result<Vec<u8>, String>;

/// Code in these is no code: a line for each picture, or for each other file.
pub const PICS: &str = "pics\u{1f}";
pub const FILES: &str = "files\u{1f}";
/// No more of it is told than this, in files and in bytes, and no more is taken out of git for pictures.
const MANY: usize = 200;
const LONG: usize = 4 << 20;
const HEAVY: u64 = 64 << 20;

/// How large one side is, and the picture that it is.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen { pub size: u64, pub shot: Option<Rc<Shot>> }
/// A line about a file: what became of it, what it's called, where it is now, and both sides.
#[derive(Clone, Debug, PartialEq)]
pub struct Row { pub how: Option<How>, pub name: String, pub at: Option<PathBuf>, pub was: Option<Seen>, pub is: Option<Seen> }
impl Row {
    fn line(&self) -> String {
        let side = |s: &Option<Seen>| s.as_ref().map_or(String::new(), |s| match &s.shot { Some(p) => format!("{}:{}:{}:{}:{}:{}", s.size, p.id, p.w, p.h, p.any as u8, p.file.display()), None => s.size.to_string() });
        [self.how.map_or("", How::letter), &self.name, &self.at.as_ref().map_or(String::new(), |p| p.to_string_lossy().into_owned()), &side(&self.was), &side(&self.is)].map(|s| s.replace(['\n', '\u{1f}'], " ")).join("\u{1f}")
    }
    fn read(l: &str) -> Option<Row> {
        let side = |s: &str| { let v: Vec<&str> = s.splitn(6, ':').collect(); let n = |i: usize| v.get(i)?.parse::<u64>().ok(); Some(Seen { size: n(0)?, shot: v.get(5).and_then(|f| Some(Rc::new(Shot { id: n(1)?, w: n(2)? as u32, h: n(3)? as u32, any: n(4)? > 0, file: f.into() }))) }) };
        let [how, name, at, was, is] = l.split('\u{1f}').collect::<Vec<_>>()[..] else { return None };
        Some(Row { how: How::of(how), name: name.into(), at: (!at.is_empty()).then(|| at.into()), was: side(was), is: side(is) })
    }
}
/// What such lines say.
pub fn rows(text: &str) -> Vec<Row> { text.lines().filter_map(Row::read).collect() }

/// All of them. `loose` are files of which nothing is known but that they were written, `text` gets the lines, and with more than one it's said which is which.
pub fn told(v: &[One], loose: &[(PathBuf, Option<u64>)], root: &Path, ask: Ask, text: &dyn Fn(&One) -> Diff, named: bool) -> String {
    let (lines, rest): (Vec<&One>, Vec<&One>) = v.iter().take(MANY).partition(|o| o.is_text());
    let mut cut = v.len() > MANY;
    let mut code = String::new();
    for o in &lines {
        code += &crate::turns::patch(&o.file, &text(o), named, Some(&o.file.at(root)).filter(|p| p.is_file()).map(|p| &**p));
        if code.len() > LONG { cut = true; break; }
    }
    // A drawing is text and a picture.
    let rest: Vec<&One> = rest.into_iter().chain(lines.into_iter().filter(|o| o.is_picture())).collect();
    let known = sizes(rest.iter().flat_map(|o| [&o.was, &o.is]), ask);
    let same = here(&rest, root, &known, ask);
    let mut left = HEAVY;
    let (mut pictures, mut others) = (vec![], vec![]);
    for (i, o) in rest.iter().enumerate() {
        let f = &o.file;
        let at = f.at(root);
        let there = std::fs::metadata(&at).ok().filter(|m| m.is_file());
        let mut side = |s: &Side, own: bool| match s {
            Side::None => None,
            Side::Here => there.as_ref().map(|m| Seen { size: m.len(), shot: o.is_picture().then(|| pics::shot(&at)).flatten().map(Rc::new) }),
            Side::Kept(k) => {
                let (id, size) = known.get(k)?;
                let shot = if !o.is_picture() { None } else if own && same[i] { pics::shot(&at) } else if *size > left { None } else { left -= size; ask(&["cat-file", "blob", id], None).ok().and_then(|b| pics::keep_as(&b, &f.path)).and_then(|p| pics::shot(&p)) };
                Some(Seen { size: *size, shot: shot.map(Rc::new) })
            }
        };
        let (was, is) = (side(&o.was, false), side(&o.is, true));
        let r = Row { how: Some(f.how), name: f.was.as_ref().map_or(shown(&f.path).into_owned(), |w| format!("{} → {}", shown(w), shown(&f.path))), at: there.map(|_| at), was, is };
        if [&r.was, &r.is].iter().any(|s| s.as_ref().is_some_and(|s| s.shot.is_some())) { pictures.push(r); } else { others.push(r); }
    }
    for (p, size) in loose.iter().take(MANY) {
        let shot = pics::is_called_so(&p.to_string_lossy()).then(|| pics::shot(p)).flatten().map(Rc::new);
        let any = shot.is_some();
        let r = Row { how: None, name: p.strip_prefix(root).unwrap_or(p).to_string_lossy().into_owned(), at: size.map(|_| p.clone()), was: None, is: size.map(|size| Seen { size, shot }) };
        if any { pictures.push(r); } else { others.push(r); }
    }
    // Those that are new first, then those with two sides, and at last what's gone.
    let place = |r: &Row| match (&r.was, &r.is) { (None, _) => 0, (Some(_), Some(_)) => 1, _ => 2 };
    pictures.sort_by_key(place);
    let kinds = [!code.is_empty(), !pictures.is_empty(), !others.is_empty()];
    let many = kinds.iter().filter(|k| **k).count() > 1;
    let title = |s: &str| if many { format!("### {s}\n\n") } else { String::new() };
    let block = |s: &str, v: &[Row]| format!("```{s}\n{}\n```\n\n", v.iter().map(Row::line).collect::<Vec<_>>().join("\n"));
    let mut out = String::new();
    if kinds[0] { out += &title(tr("文本")); out += &code; }
    if kinds[1] { out += &title(tr_as("图片", "kind")); out += &block(PICS, &pictures); }
    if kinds[2] { out += &title(tr("其他文件")); out += &block(FILES, &others); }
    if cut { out += tr("\n> 改动太多，只显示前面的。\n"); }
    out
}

/// What git calls each of them and how large it is, all asked at once.
fn sizes<'a>(v: impl Iterator<Item = &'a Side>, ask: Ask) -> HashMap<String, (String, u64)> {
    let v: Vec<&String> = v.filter_map(|s| if let Side::Kept(k) = s { Some(k) } else { None }).filter(|k| !k.contains('\n')).collect();
    if v.is_empty() { return HashMap::new(); }
    let all: Vec<u8> = v.iter().flat_map(|k| [&*real(k), b"\n"].concat()).collect();
    let o = ask(&["cat-file", "--batch-check=%(objecttype) %(objectname) %(objectsize)"], Some(&all)).unwrap_or_default();
    v.into_iter().zip(say(&o).lines()).filter_map(|(k, l)| { let mut p = l.strip_prefix("blob ")?.split(' '); Some((k.clone(), (p.next()?.to_owned(), p.next()?.parse().ok()?))) }).collect()
}
/// Which of the pictures are in the folder just as git has them. Those don't have to be taken out of it.
fn here(v: &[&One], root: &Path, known: &HashMap<String, (String, u64)>, ask: Ask) -> Vec<bool> {
    let mut out = vec![false; v.len()];
    let want: Vec<(usize, String, &str)> = v.iter().enumerate().filter(|(_, o)| o.is_picture()).filter_map(|(i, o)| {
        let Side::Kept(k) = &o.is else { return None };
        let (id, size) = known.get(k)?;
        let p = o.file.at(root);
        std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() == *size).then(|| p.to_str().filter(|p| !p.contains('\n')).map(|p| (i, p.to_owned(), id.as_str())))?
    }).collect();
    if want.is_empty() { return out; }
    let all = want.iter().map(|w| format!("{}\n", w.1)).collect::<String>();
    let o = ask(&["hash-object", "--no-filters", "--stdin-paths"], Some(all.as_bytes())).unwrap_or_default();
    for ((i, _, id), l) in want.iter().zip(say(&o).lines()) { out[*i] = l == *id; }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::md::{Block, read};
    #[test]
    fn a_line_says_all_there_is_to_a_file() {
        let shot = Rc::new(Shot { id: 7, file: "/a:b/图 1.png".into(), w: 3, h: 4, any: true });
        for r in [Row { how: Some(How::Changed), name: "a → b".into(), at: Some("/x/b".into()), was: Some(Seen { size: 5, shot: None }), is: Some(Seen { size: 6, shot: Some(shot) }) }, Row { how: None, name: "x".into(), at: None, was: None, is: None }] { assert_eq!(rows(&r.line()), [r]); }
        assert!(rows("x\n\n").is_empty());
    }
    #[test]
    fn each_kind_has_its_place() {
        let d = std::env::temp_dir().join(format!("lmd-sides-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let d = d.canonicalize().unwrap();
        let sh = |s: &str| { let o = std::process::Command::new("sh").args(["-ec", s]).current_dir(&d).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b").env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b").output().unwrap(); assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); String::from_utf8_lossy(&o.stdout).trim().to_owned() };
        let png = |n: &str, w: u8| { let mut b = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\0\0\0\0\x05\x08\x06\0\0\0".to_vec(); b[19] = w; b.extend([0; 40]); std::fs::write(d.join(n), b).unwrap(); };
        sh("git init -q; echo 1 > a.txt; printf 'a\\0b' > bin; echo '<svg width=\"4\" height=\"4\"/>' > s.svg");
        for (n, w) in [("old.png", 3), ("gone.png", 5), ("same name.png", 3)] { png(n, w); }
        sh("git add .; git commit -qm 1; echo 2 >> a.txt; printf 'a\\0bc' > bin; echo '<svg width=\"8\" height=\"4\"/>' > s.svg; rm gone.png; git mv 'same name.png' moved.png");
        png("old.png", 9);
        png("new.png", 6);
        sh("git add -A; git commit -qm 2");
        let ask = |a: &[&str], i: Option<&[u8]>| crate::git::git(&d, true, a, i);
        let files = crate::git::listed(&ask(&["diff-tree", "-r", "-M", "-z", "--raw", "--numstat", "HEAD^", "HEAD"], None).unwrap());
        // One that's written over later is still shown as it was then.
        png("new.png", 12);
        let v: Vec<One> = files.iter().map(|f| One::of(f, "HEAD^:", Some("HEAD:"))).collect();
        let s = told(&v, &[(d.join("x.log"), Some(9))], &d, &ask, &|_| crate::git::parse("@@ -1 +1,2 @@\n 1\n+2\n"), true);
        let b = read(&s);
        let titles: Vec<&str> = b.iter().filter_map(|b| if let Block::Title(_, w) = b { Some(&*w.text) } else { None }).collect();
        assert_eq!(titles, ["文本", "图片", "其他文件"]);
        let of = |k: &str| b.iter().find_map(|b| if let Block::Code { lang, text, .. } = b { lang.starts_with(k).then(|| rows(text)) } else { None }).unwrap();
        let wide = |s: &Option<Seen>| s.as_ref().and_then(|s| s.shot.as_ref()).map(|s| s.w);
        assert_eq!(of(PICS).iter().map(|r| (&*r.name, wide(&r.was), wide(&r.is))).collect::<Vec<_>>(), [("new.png", None, Some(6)), ("same name.png → moved.png", Some(3), Some(3)), ("old.png", Some(3), Some(9)), ("s.svg", Some(4), Some(8)), ("gone.png", Some(5), None)]);
        assert_eq!(of(FILES).iter().map(|r| (&*r.name, r.how, r.was.as_ref().map(|s| s.size), r.is.as_ref().map(|s| s.size))).collect::<Vec<_>>(), [("bin", Some(How::Changed), Some(3), Some(4)), ("x.log", None, None, Some(9))]);
        assert_eq!(of(PICS)[2].is.as_ref().unwrap().shot.as_ref().unwrap().file, d.join("old.png"));
        // With one kind alone nothing has to be said about which.
        assert!(!told(&v[..1], &[], &d, &ask, &|_| Diff::default(), true).contains('#'));
        std::fs::remove_dir_all(d).unwrap();
    }
}
