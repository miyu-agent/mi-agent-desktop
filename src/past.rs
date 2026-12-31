//! What was typed before, here and in LiteMiyu's terminal, and what's shown to find something of it again.

use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use qingqi::edit::TextEdit;
use qingqi::scroll::Scroll;
use serde_json::{Value, json};

/// No more than this many are listed, from so much at the end of a file.
const MANY: usize = 1000;
const FAR: u64 = 256 << 10;
/// One that's longer isn't kept.
const LONG: usize = 64 << 10;

/// Something that was typed: when, in seconds since 1970, or 0 if that isn't known. `turn` is the one it began.
#[derive(Clone, PartialEq, Debug)]
pub struct Said { pub at: i64, pub text: String, pub turn: Option<i64> }

/// Ours. LiteMiyu's own is only read.
pub fn file() -> PathBuf { crate::keep::file().with_file_name("history.jsonl") }
fn theirs() -> PathBuf { crate::keep::litemiyu().join("state/history.jsonl") }

/// What one line holds. Half a line may be before it, if something ended while it wrote that.
fn line(l: &str, of: Option<&str>) -> Option<Said> {
    let l = &l[l.rfind("{\"at\":").or_else(|| l.rfind("{\"text\":"))?..];
    let v: Value = serde_json::from_str(l).ok()?;
    if of.is_some() && v["session"].as_str() != of { return None; }
    let mut text = v["text"].as_str()?.to_owned();
    // What was pasted there is only named in it. A picture can't come back.
    for b in v["blocks"].as_array().into_iter().flatten().rev() {
        let (Some(a), Some(z)) = (b["start"].as_u64(), b["end"].as_u64()) else { continue };
        let (a, z) = (a as usize, z as usize);
        if text.get(a..z).is_none() { continue; }
        if b["image"] == true { text.replace_range(a..z, ""); } else if b["path"].is_null() && let Some(t) = b["text"].as_str() { text.replace_range(a..z, t); }
    }
    let text = text.trim().to_owned();
    (!text.is_empty()).then(|| Said { at: v["at"].as_i64().unwrap_or(0) / 1000, text, turn: None })
}
fn end(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let from = f.metadata().ok()?.len().saturating_sub(FAR);
    f.seek(SeekFrom::Start(from)).ok()?;
    let mut b = vec![];
    f.take(FAR).read_to_end(&mut b).ok()?;
    let s = String::from_utf8_lossy(&b).into_owned();
    Some(if from > 0 { s.split_once('\n').map(|s| s.1.to_owned()).unwrap_or_default() } else { s })
}
/// All of it, the newest first and nothing twice: only what was typed in this session, if there's one.
fn all(files: &[PathBuf], of: Option<&str>) -> Vec<Said> {
    let mut v: Vec<Said> = files.iter().filter_map(|f| end(f)).flat_map(|s| s.lines().rev().filter_map(|l| line(l, of)).collect::<Vec<_>>()).collect();
    v.sort_by_key(|s| std::cmp::Reverse(s.at));
    let mut seen = std::collections::HashSet::new();
    v.retain(|s| seen.insert(s.text.clone()));
    v.truncate(MANY);
    v
}
pub fn read(of: Option<&str>) -> Vec<Said> { all(&[file(), theirs()], of) }

/// Keeps one more.
pub fn add(p: &Path, text: &str, session: Option<&str>) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let text = text.trim();
    if text.is_empty() || text.len() > LONG { return Ok(()); }
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    let open = |p: &Path, new: bool| std::fs::OpenOptions::new().create(true).append(!new).write(true).truncate(new).mode(0o600).open(p);
    if std::fs::metadata(p).is_ok_and(|m| m.len() > FAR * 4) && let Some(s) = end(p) {
        let new = p.with_extension(format!("{}.new", std::process::id()));
        open(&new, true)?.write_all(s.as_bytes())?;
        std::fs::rename(&new, p)?;
    }
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    // The time comes first, as in LiteMiyu's.
    let rest = json!({"text": text, "session": session}).to_string();
    open(p, false)?.write_all(format!("{{\"at\":{at},{}\n", &rest[1..]).as_bytes())
}

/// What the arrows bring back into the field. `at` counts from 1, and 0 is what was in it before.
pub struct Recall { pub all: Vec<String>, pub at: usize, pub draft: String }

/// How high what's chosen is below the list.
pub const BELOW: f32 = 96.0;
/// The list in which one of them is found.
pub struct Picker { /** They're the messages of this session, and one is gone to. */ pub jump: bool, pub find: TextEdit, all: Vec<Said>, /** Those that fit, the newest last. */ pub rows: Vec<usize>, pub at: usize, pub scroll: Scroll, /** What's chosen is to be brought into sight. */ wanted: bool, /** So often something else was looked for. */ pub turn: u32, /** Where it is, in points, and how high its list is. */ pub area: [f32; 4], pub list: f32 }
impl Picker {
    /// `all` has the newest first.
    pub fn new(jump: bool, all: Vec<Said>) -> Self { let mut p = Picker { turn: 0, jump, find: TextEdit::default(), all, rows: vec![], at: 0, scroll: Scroll::default(), wanted: true, area: [0.0; 4], list: 0.0 }; p.filter(); p }
    pub fn filter(&mut self) {
        let find = self.find.text.to_lowercase();
        let words: Vec<&str> = find.split_whitespace().collect();
        let fits = |s: &Said| { let mut n = s.text.len().min(1024); while !s.text.is_char_boundary(n) { n -= 1; } let t = s.text[..n].to_lowercase(); words.iter().all(|w| t.contains(w)) };
        self.rows = (0..self.all.len()).rev().filter(|i| fits(&self.all[*i])).collect();
        self.at = self.rows.len().saturating_sub(1);
        (self.wanted, self.turn) = (true, self.turn.wrapping_add(1));
    }
    pub fn step(&mut self, by: isize) { self.at = self.at.saturating_add_signed(by).min(self.rows.len().saturating_sub(1)); self.wanted = true; }
    /// Above the field, which is at `r`, as high as it needs to be and there's room for.
    pub fn place(&mut self, r: [f32; 4], row: f32, field: f32) {
        let around = 6.0 * 2.0 + field + 6.0 + if self.is_wide(r[2]) { 0.0 } else { BELOW };
        let room = (r[1] - 16.0).min(520.0).max(around + row * 2.0);
        // It doesn't get smaller while something is looked for.
        self.list = ((room - around) / row).floor().min(self.all.len().max(3) as f32) * row;
        let h = self.list + around;
        self.area = [r[0], (r[1] - 8.0 - h).max(4.0), r[2], h];
        self.scroll.fit(self.list, self.rows.len() as f32 * row);
        if std::mem::take(&mut self.wanted) { self.scroll.show(self.at as f32 * row, row, 0.0); }
    }
    /// Whether what's chosen is shown whole beside the list, or below it.
    pub fn is_wide(&self, w: f32) -> bool { w >= 640.0 }
    pub fn row(&self, i: usize) -> Option<&Said> { self.rows.get(i).map(|i| &self.all[*i]) }
    pub fn now(&self) -> Option<&Said> { self.row(self.at) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn place(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("lmd-past-{n}-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); d }
    #[test]
    fn what_was_typed_comes_back() {
        let d = place("a");
        let (a, b) = (d.join("a"), d.join("b"));
        for (t, s) in [("一", "x"), ("说 \"二\"\n还有 {\"at\":1", "y"), ("一", "y"), ("  ", "y")] { add(&a, t, Some(s)).unwrap(); std::thread::sleep(std::time::Duration::from_millis(2)); }
        assert_eq!(std::fs::read_to_string(&a).unwrap().lines().count(), 3);
        // The terminal's: half a line before one, one without a time, something pasted and a picture.
        std::fs::write(&b, concat!("{\"at\":17,\"te{\"at\":1000,\"text\":\"看：[已粘贴 2 行]和[图片 2]😀\",\"session\":\"s\",\"blocks\":[{\"start\":6,\"end\":23,\"text\":\"甲\\n乙\"},{\"start\":26,\"end\":36,\"text\":\"[图片 2]\",\"image\":true,\"path\":\"/x\"}]}\n{\"text\":\"旧\"}\nnothing\n")).unwrap();
        let t = |v: Vec<Said>| v.into_iter().map(|s| s.text).collect::<Vec<_>>();
        assert_eq!(t(all(&[a.clone(), b.clone()], None)), ["一", "说 \"二\"\n还有 {\"at\":1", "看：甲\n乙和😀", "旧"]);
        assert_eq!((t(all(&[a.clone(), b.clone()], Some("x"))), t(all(&[a, b, d.join("none")], Some("s")))), (vec!["一".to_owned()], vec!["看：甲\n乙和😀".to_owned()]));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn it_does_not_grow_for_ever() {
        let d = place("b");
        let p = d.join("sub/h");
        let long = "长".repeat(LONG / 3);
        for i in 0..20 { add(&p, &format!("{i}{}", &long[..long.len() - 9]), None).unwrap(); }
        add(&p, &format!("{long}长"), None).unwrap();
        assert!(std::fs::metadata(&p).unwrap().len() < FAR * 5 && all(&[p], None)[0].text.starts_with("19"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn one_is_found() {
        let v = ["新的 Alpha", "中间", "旧的 alpha 二"].map(|t| Said { at: 0, text: t.into(), turn: None }).into();
        let mut p = Picker::new(false, v);
        let now = |p: &Picker| p.now().map(|s| s.text.clone()).unwrap_or_default();
        assert_eq!((p.rows.clone(), now(&p)), (vec![2, 1, 0], "新的 Alpha".into()));
        p.step(-1); assert_eq!(now(&p), "中间");
        p.step(-9); p.step(-1); assert_eq!(now(&p), "旧的 alpha 二");
        p.find.insert("ALPHA 的"); p.filter();
        assert_eq!((p.rows.len(), now(&p)), (2, "新的 Alpha".into()));
        p.find.insert("没有"); p.filter(); p.step(1);
        assert!(p.now().is_none());
    }
}
