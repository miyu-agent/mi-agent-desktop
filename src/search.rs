//! Looks for words in all sessions. LiteMiyu keeps each one in a file of its own. They're only read here, and nothing of them is kept.

use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use qingqi::window::Waker;
use serde_json::Value;

/// So much is read at once, and so much of a line shows what kind it is.
const BLOCK: usize = 64 << 10;
const HEAD: u64 = 16;
/// What's said in a line that's longer isn't looked through. Lines of tools aren't taken in at all.
const LONG: u64 = 8 << 20;
/// Every other line is passed over unread.
const KINDS: [&str; 8] = ["user", "assistant", "cut", "end", "compact", "withdraw", "revert", "unrevert"];
/// So many characters are shown before what was found, and after it.
const BEFORE: usize = 30;
const AFTER: usize = 120;

/// What was found in a session: the newest message with all of the words.
#[derive(Clone, PartialEq, Debug)]
pub struct Hit { pub session: String, /** The number LiteMiyu gives the turn: the line it begins with, counted from 1. */ pub turn: Option<i64>, /** The user said it, or the AI. */ pub mine: bool, /** What's around it, in one line. */ pub text: String, /** Where it is in that, in bytes. */ pub at: Range<usize>, /** So many more messages of this session have the words. */ pub more: u32 }

/// Capital letters are the same as small ones. Every character stays one, so that they can be counted.
fn fold(s: &str) -> String { s.chars().map(|c| { let mut l = c.to_lowercase(); match (l.next(), l.next()) { (Some(l), None) => l, _ => c } }).collect() }
/// All blanks in a row are one space.
fn flat(s: &str) -> String {
    let (mut out, mut blank) = (String::new(), false);
    for c in s.chars() { if !c.is_whitespace() { out.push(c); } else if !blank { out.push(' '); } blank = c.is_whitespace(); }
    out
}

/// What's looked for: all of the words, and what was typed as a whole, which is shown rather than one of them.
struct Ask { words: Vec<String>, whole: String }
impl Ask {
    fn new(q: &str) -> Self { let whole = fold(crate::talk::clean(q).trim()); Ask { words: whole.split_whitespace().map(String::from).collect(), whole } }
    fn fits(&self, low: &str) -> bool { self.words.iter().all(|w| low.contains(w.as_str())) }
    fn show(&self, text: &str) -> Option<(String, Range<usize>)> {
        let low = fold(text);
        if !self.fits(&low) { return None; }
        let (at, what) = [&self.whole, self.words.first()?].into_iter().find_map(|w| Some((low.find(w.as_str())?, w)))?;
        // In small letters it may have other bytes, but not other characters.
        let from = text.char_indices().nth(low[..at].chars().count())?.0;
        let to = text[from..].char_indices().nth(what.chars().count()).map_or(text.len(), |c| from + c.0);
        let start = text[..from].char_indices().rev().take(BEFORE).last().map_or(from, |c| c.0);
        let end = text[to..].char_indices().nth(AFTER).map_or(text.len(), |c| to + c.0);
        let mut s = if text[..start].trim().is_empty() { String::new() } else { "…".into() };
        s += flat(&text[start..from]).trim_start();
        let at = s.len();
        s += &flat(&text[from..to]);
        let at = at..s.len();
        s += flat(&text[to..end]).trim_end();
        if !text[end..].trim().is_empty() { s.push('…'); }
        Some((s, at))
    }
}

/// Only a file, and not one that a link leads to.
fn open(p: &Path) -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::File::options().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK).open(p).ok()?;
    f.metadata().is_ok_and(|m| m.is_file()).then_some(f)
}
/// It's a session of the user's, and not one that another session has sent off.
fn is_own(dir: &Path) -> bool {
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir()) { return false; }
    let mut s = vec![];
    if let Some(f) = open(&dir.join("meta.json")) { f.take(LONG).read_to_end(&mut s).ok(); }
    !serde_json::from_slice::<Value>(&s).is_ok_and(|v| v["parent"].as_str().is_some_and(|p| !p.is_empty()))
}
/// The words in a line as they're shown, if someone has said them. What the program itself has told the AI isn't that, nor is what other sessions send.
fn said(mine: bool, v: &Value) -> Option<String> {
    let has = |k: &str| v.get(k).is_some();
    if !mine { return v["text"].as_str().map(crate::talk::clean); }
    if has("cut") || has("from") || has("peer") || has("job") || has("woke") && !has("typed") { return None; }
    let mut s = v[if has("shell") { "shell" } else if has("typed") { "typed" } else { "text" }].as_str()?.to_owned();
    // The names of pictures were put in for the AI.
    for i in v["images"].as_array().into_iter().flatten() {
        let mark = format!("[{}]", i["name"].as_str().unwrap_or_default());
        if let Some(at) = s.rfind(&mark) { s.replace_range(s[..at].strip_suffix('\n').map_or(at, str::len)..at + mark.len(), ""); }
    }
    Some(crate::talk::clean(&s))
}

/// Lines that turns are made of: the first that's for the AI begins one, `Alone` is one by itself, and `Over` ends one, unless it's gone on with later.
#[derive(Clone, Copy, PartialEq)]
enum Mark { Begin, Alone, Over(bool) }
/// Where each turn begins, as `Log::turns` in LiteMiyu has it.
fn turns(marks: &[(u64, Mark)]) -> Vec<u64> {
    let (mut all, mut open) = (vec![], false);
    for (row, m) in marks {
        match m { Mark::Over(done) => open &= !done, _ if open => {} m => { all.push(*row); open = *m == Mark::Begin; } }
    }
    all
}
/// What a line does to turns.
fn mark(kind: &str, v: &Value) -> Option<Mark> { match kind { "user" | "cut" => Some(Mark::Begin), "end" => Some(Mark::Over(v["reason"] != "restarted")), "compact" if v["trigger"] != "auto" => Some(Mark::Alone), _ => None } }
/// The lines that were taken back, from one up to another, counted from 0. If one of the pairs is wrong, none counts.
fn skipped(v: &Value) -> Vec<Range<u64>> { v["skip"].as_array().and_then(|s| s.iter().map(|p| match &p.as_array()?[..] { [a, b] => Some(a.as_u64()?..b.as_u64()?), _ => None }).collect()).unwrap_or_default() }
/// Reads the rest of a line, or goes past it if it's too long. Whether it's all there.
fn rest(f: &mut BufReader<std::fs::File>, line: &mut Vec<u8>) -> std::io::Result<bool> {
    if line.ends_with(b"\n") || f.by_ref().take(LONG).read_until(b'\n', line)? < LONG as usize || line.ends_with(b"\n") { return Ok(true); }
    f.skip_until(b'\n')?;
    Ok(false)
}

/// Looks through one session. None also if `gone` says that it's no longer wanted.
fn look(dir: &Path, ask: &Ask, gone: &dyn Fn() -> bool) -> Option<Hit> {
    if !is_own(dir) { return None; }
    let mut f = BufReader::with_capacity(BLOCK, open(&dir.join("log.jsonl"))?);
    let (mut line, mut marks, mut hits, mut undone) = (vec![], vec![], vec![], 0u32);
    // Every line counts, also an empty one and one that can't be read.
    for row in 0u64.. {
        if gone() { return None; }
        line.clear();
        line.shrink_to(BLOCK);
        if f.by_ref().take(HEAD).read_until(b'\n', &mut line).ok()? == 0 { break; }
        let name = line.strip_prefix(b"{\"k\":\"").and_then(|l| l.split(|b| *b == b'"').next()).unwrap_or_default();
        let Some(&kind) = KINDS.iter().find(|k| k.as_bytes() == name) else {
            if !line.ends_with(b"\n") { f.skip_until(b'\n').ok()?; }
            continue;
        };
        // One that's too long isn't read, but it's still what it is.
        let Some(v) = (if rest(&mut f, &mut line).ok()? { serde_json::from_slice::<Value>(&line).ok() } else { Some(Value::Null) }) else { continue };
        match kind {
            "withdraw" => for p in skipped(&v) { marks.retain(|m: &(u64, Mark)| !p.contains(&m.0)); hits.retain(|h: &(u64, bool, u64)| !p.contains(&h.0)); },
            "revert" => undone += 1,
            "unrevert" => undone = undone.saturating_sub(1),
            _ => marks.extend(mark(kind, &v).map(|m| (row, m))),
        }
        let mine = kind == "user";
        if (mine || kind == "assistant") && said(mine, &v).is_some_and(|s| ask.fits(&fold(&s))) { hits.push((row, mine, f.stream_position().ok()? - line.len() as u64)); }
    }
    // An old one, and it isn't known what was taken back. LiteMiyu doesn't open it either.
    if undone > 0 { return None; }
    let turns = turns(&marks);
    while let Some((row, mine, at)) = hits.pop() {
        line.clear();
        f.seek(SeekFrom::Start(at)).ok()?;
        rest(&mut f, &mut line).ok()?;
        let Some((text, at)) = serde_json::from_slice(&line).ok().and_then(|v| ask.show(&said(mine, &v)?)) else { continue };
        // What comes before the first turn belongs to it.
        let turn = turns.get(turns.partition_point(|t| *t <= row).saturating_sub(1)).map(|t| *t as i64 + 1);
        return Some(Hit { session: dir.file_name()?.to_string_lossy().into_owned(), turn, mine, text, at, more: hits.len() as u32 });
    }
    None
}

/// A turn of a session: the number LiteMiyu gives it, when it began, in milliseconds since 1970 or 0, how the message begins, and whether commands were run.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Told { pub turn: i64, pub at: f64, pub said: String, pub did: bool }
/// All turns of a session that weren't taken back, the first one first.
pub fn outline(id: &str) -> Option<Vec<Told>> { if id.is_empty() || id.starts_with('.') || id.contains('/') { return None; } sketch(&crate::agent::home().join("data/sessions").join(id)) }
fn sketch(dir: &Path) -> Option<Vec<Told>> {
    let mut f = BufReader::with_capacity(BLOCK, open(&dir.join("log.jsonl"))?);
    let (mut line, mut marks, mut told) = (vec![], vec![], Vec::<(u64, Told)>::new());
    for row in 0u64.. {
        line.clear();
        line.shrink_to(BLOCK);
        if f.by_ref().take(HEAD).read_until(b'\n', &mut line).ok()? == 0 { break; }
        let name = line.strip_prefix(b"{\"k\":\"").and_then(|l| l.split(|b| *b == b'"').next()).unwrap_or_default();
        let Some(&kind) = KINDS.iter().find(|k| k.as_bytes() == name) else {
            if !line.ends_with(b"\n") { f.skip_until(b'\n').ok()?; }
            continue;
        };
        let v = if rest(&mut f, &mut line).ok()? { serde_json::from_slice::<Value>(&line).unwrap_or_default() } else { Value::Null };
        if let Some(m) = mark(kind, &v) { marks.push((row, m)); }
        if kind == "withdraw" { for p in skipped(&v) { marks.retain(|m| !p.contains(&m.0)); told.retain(|t| !p.contains(&t.0)); } }
        if matches!(kind, "user" | "assistant") {
            let said = if kind == "user" { said(true, &v).map_or(String::new(), |s| flat(s.trim()).chars().take(AFTER).collect()) } else { String::new() };
            told.push((row, Told { turn: 0, at: v["at"].as_f64().unwrap_or(0.0), said, did: v["calls"].as_array().is_some_and(|c| !c.is_empty()) }));
        }
    }
    let turns = turns(&marks);
    Some(turns.iter().enumerate().map(|(i, t)| {
        let v = &told[told.partition_point(|x| x.0 < *t)..turns.get(i + 1).map_or(told.len(), |n| told.partition_point(|x| x.0 < *n))];
        Told { turn: *t as i64 + 1, at: v.iter().map(|x| x.1.at).find(|a| *a > 0.0).unwrap_or(0.0), said: v.iter().find(|x| !x.1.said.is_empty()).map_or(String::new(), |x| x.1.said.clone()), did: v.iter().any(|x| x.1.did) }
    }).collect())
}

/// Whether a session is called as what was said first in it begins, and more was said there. LiteMiyu takes so many characters of the first line, or what the user wants it to be called.
fn cut(dir: &Path, title: &str) -> bool {
    let mut s = vec![];
    if open(&dir.join("meta.json")).is_none_or(|f| f.take(LONG).read_to_end(&mut s).is_err()) { return false; }
    let Ok(v) = serde_json::from_slice::<Value>(&s) else { return false };
    // With a name of its own it's called that.
    if title.is_empty() || v["title"].as_str() != Some("") || v["preview"].as_str() != Some(title) { return false; }
    let Some(f) = open(&dir.join("log.jsonl")) else { return false };
    let (mut f, mut line) = (BufReader::with_capacity(BLOCK, f), vec![]);
    loop {
        line.clear();
        match f.by_ref().take(HEAD).read_until(b'\n', &mut line) { Ok(n) if n > 0 => {} _ => return false }
        if !line.starts_with(b"{\"k\":\"user\"") { if !line.ends_with(b"\n") && f.skip_until(b'\n').is_err() { return false; } continue; }
        let Some(s) = rest(&mut f, &mut line).ok().filter(|all| *all).and_then(|_| serde_json::from_slice(&line).ok()).and_then(|v| said(true, &v)) else { continue };
        return s.trim().lines().next().and_then(|l| l.strip_prefix(title)).is_some_and(|l| !l.trim().is_empty());
    }
}
/// The same, looked up once for each title, and again when a turn begins or ends.
pub fn is_cut(id: &str, title: &str, busy: bool) -> bool {
    type Known = std::collections::HashMap<String, (String, bool, bool)>;
    thread_local!(static KNOWN: std::cell::RefCell<Known> = Default::default());
    if id.is_empty() || id.starts_with('.') || id.contains('/') { return false; }
    KNOWN.with_borrow_mut(|k| match k.get(id) {
        Some((t, b, is)) if t == title && *b == busy => *is,
        _ => { let is = cut(&crate::agent::home().join("data/sessions").join(id), title); k.insert(id.into(), (title.into(), busy, is)); is }
    })
}

/// What the thread and the window tell each other.
#[derive(Default)]
struct Desk { want: Option<(Ask, Vec<String>)>, got: Vec<Hit>, busy: bool, /** There's a thread. */ runs: bool }
struct Shared { desk: Mutex<Desk>, /** Counts the questions, so that the thread sees that it's no longer asked. */ round: AtomicU32, /** Where they are, if not where LiteMiyu has them by then. */ sessions: Option<PathBuf>, waker: Option<Waker> }
impl Shared {
    fn wake(&self) { if let Some(w) = &self.waker { w.wake(); } }
    /// Until nothing more is asked.
    fn work(&self) {
        loop {
            let mut d = self.desk.lock().unwrap();
            let Some((ask, ids)) = d.want.take() else {
                d.runs = false;
                if std::mem::take(&mut d.busy) { drop(d); self.wake(); }
                return;
            };
            let round = self.round.load(Ordering::Relaxed);
            drop(d);
            let gone = || self.round.load(Ordering::Relaxed) != round;
            let at = self.sessions.clone().unwrap_or_else(|| crate::agent::home().join("data/sessions"));
            for id in ids {
                if gone() { break; }
                if id.is_empty() || id.starts_with('.') || id.contains('/') { continue; }
                let Some(h) = look(&at.join(id), &ask, &gone) else { continue };
                let mut d = self.desk.lock().unwrap();
                if gone() { break; }
                d.got.push(h);
                // What comes until it's taken is taken with it.
                if d.got.len() == 1 { drop(d); self.wake(); }
            }
        }
    }
}

pub struct Search { /** At most one of each session, in the order they were asked for. */ pub hits: Vec<Hit>, pub busy: bool, shared: Arc<Shared> }
impl Search {
    pub fn new(waker: Option<Waker>) -> Self { Search::at(None, waker) }
    fn at(sessions: Option<PathBuf>, waker: Option<Waker>) -> Self { Search { hits: vec![], busy: false, shared: Arc::new(Shared { desk: Default::default(), round: AtomicU32::new(0), sessions, waker }) } }
    /// Looks for all the words of `q` in these sessions, the last used first. What was asked before is forgotten. Without a word there's nothing to look for.
    pub fn ask(&mut self, q: &str, sessions: Vec<String>) {
        self.stop();
        let ask = Ask::new(q);
        if ask.words.is_empty() { return; }
        let mut d = self.shared.desk.lock().unwrap();
        (d.want, d.busy) = (Some((ask, sessions)), true);
        if !d.runs {
            let s = self.shared.clone();
            d.runs = std::thread::Builder::new().name("search".into()).spawn(move || s.work()).is_ok();
            if !d.runs { *d = Desk::default(); }
        }
        self.busy = d.busy;
    }
    /// Takes in what has been found since. Whether there's anything new, also that it's over.
    pub fn take(&mut self) -> bool {
        let mut d = self.shared.desk.lock().unwrap();
        let new = !d.got.is_empty() || d.busy != self.busy;
        self.hits.append(&mut d.got);
        self.busy = d.busy;
        new
    }
    /// Lets go of everything. The thread ends as soon as it's done with the line it reads.
    pub fn stop(&mut self) {
        let mut d = self.shared.desk.lock().unwrap();
        self.shared.round.fetch_add(1, Ordering::Relaxed);
        *d = Desk { runs: d.runs, ..Desk::default() };
        (self.hits, self.busy) = (vec![], false);
    }
}
impl Drop for Search { fn drop(&mut self) { self.stop(); } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_title_that_was_cut_is_known() {
        let d = std::env::temp_dir().join(format!("lmd-cut-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let put = |name: &str, title: &str, said: &str| {
            std::fs::write(d.join("meta.json"), json!({"id": "x", "title": name, "preview": title}).to_string()).unwrap();
            std::fs::write(d.join("log.jsonl"), format!("{}\n{}\n{}\n", r#"{"k":"model","model":"m"}"#, r#"{"k":"user","text":"x","job":"j"}"#, serde_json::to_string(&json!({"k": "user", "text": said})).unwrap())).unwrap();
        };
        for (name, title, said, is) in [("", "把列表", "  把列表改好\n再说", true), ("", "把列表", "把列表\n改好", false), ("", "把列表", "把列表 ", false), ("把列表", "把列表", "把列表改好", false), ("", "别的", "把列表改好", false)] { put(name, title, said); assert_eq!(cut(&d, title), is, "{name} {title} {said}"); }
        assert!(!cut(&d, "把列"));
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn turns_are_told_in_short() {
        let d = place("outline");
        let l = [json!({"k":"user","text":"一\n二","at":10}), json!({"k":"assistant","calls":[{"id":"1"}],"at":20}), json!({"k":"tool","id":"1"}), json!({"k":"end","reason":"completed"}), json!({"k":"user","text":"取消的","at":30}), json!({"k":"end","reason":"completed"}), json!({"k":"withdraw","skip":[[4,6]]}), json!({"k":"user","text":"三","at":40}), json!({"k":"assistant","text":"好"}), json!({"k":"end","reason":"completed"})];
        // `k` comes first in LiteMiyu's own lines.
        std::fs::write(d.join("log.jsonl"), l.iter().map(|v| { let mut o = v.as_object().unwrap().clone(); let k = o.remove("k").unwrap(); let r = Value::from(o).to_string(); format!("{{\"k\":{k}{}{}\n", if r.len() > 2 { "," } else { "" }, &r[1..]) }).collect::<String>()).unwrap();
        assert_eq!(sketch(&d).unwrap(), [Told { turn: 1, at: 10.0, said: "一 二".into(), did: true }, Told { turn: 8, at: 40.0, said: "三".into(), did: false }]);
        assert!(sketch(&d.join("none")).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }
    use serde_json::json;
    use std::time::{Duration, Instant};
    fn place(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("lmd-search-{n}-{}", std::process::id())); std::fs::remove_dir_all(&d).ok(); std::fs::create_dir_all(&d).unwrap(); d }
    fn session(d: &Path, id: &str, lines: &[&str]) -> PathBuf { let s = d.join(id); std::fs::create_dir_all(&s).unwrap(); std::fs::write(s.join("log.jsonl"), lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap(); s }
    fn find(d: &Path, q: &str) -> Option<Hit> { look(d, &Ask::new(q), &|| false) }
    /// The turn, whose words they are and how many more there are.
    fn short(d: &Path, q: &str) -> Option<(Option<i64>, bool, u32)> { find(d, q).map(|h| (h.turn, h.mine, h.more)) }
    /// A line as LiteMiyu writes it, with the kind first.
    fn u(t: &str) -> String { format!("{{\"k\":\"user\",\"context\":\"背景\",\"text\":{},\"at\":1}}", json!(t)) }
    fn a(t: &str) -> String { format!("{{\"k\":\"assistant\",\"reasoning\":\"思考过\",\"text\":{},\"calls\":[{{\"id\":\"1\",\"name\":\"shell\",\"args\":\"{{\\\"command\\\":\\\"参数\\\"}}\"}}],\"at\":1}}", json!(t)) }
    const END: &str = r#"{"k":"end","reason":"completed","at":1}"#;
    fn wait(s: &mut Search) { let t = Instant::now(); while s.busy { s.take(); std::thread::sleep(Duration::from_millis(1)); assert!(t.elapsed() < Duration::from_secs(20)); } }

    #[test]
    fn words_are_found_as_they_are_written() {
        let d = place("words");
        let s = session(&d, "s", &[&u("说 \"a\\n 和 \"a\n第二行 C:\\dir"), &a("ÄPFEL und Birnen，中文 😀 完"), r#"{"k":"user","text":"\u4e2d\u6587\ud83d\ude00 \/x\/ \u0041B"}"#]);
        for (q, turn, mine) in [("\"a\\n", 1, true), ("c:\\DIR", 1, true), ("äpfel", 1, false), ("birnen ÄPF", 1, false), ("中文😀", 1, true), ("/x/ ab", 1, true)] { assert_eq!(find(&s, q).map(|h| (h.turn, h.mine)), Some((Some(turn), mine)), "{q}"); }
        assert_eq!(short(&s, "中文"), Some((Some(1), true, 1)));
        // Both are there, but not in one message. What people don't see isn't looked through, nor how it's written.
        for q in ["birnen dir", "背景", "思考过", "参数", "shell", "u4e2d", "\\u4e2d", "\\/x", "没有的"] { assert_eq!(find(&s, q), None, "{q}"); }
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn it_is_shown_in_one_line() {
        let show = |q: &str, t: &str| Ask::new(q).show(t).map(|(s, r)| { let f = s[r.clone()].to_owned(); (s, r.start, f) });
        assert_eq!(show("b", " \n甲\n\n b\tc "), Some(("甲 b c".into(), 4, "b".into())));
        // What was typed as a whole is rather shown than its first word.
        assert_eq!(show("two  one", "one two one\ntwo  ONE"), Some(("one two one two ONE".into(), 12, "two ONE".into())));
        assert_eq!(show("one three", "zero ONE two three").unwrap().1, 5);
        let long = format!("{}ẞ{}", "长".repeat(500), "尾 ".repeat(500));
        let (s, at, f) = show("ß", &long).unwrap();
        assert_eq!((s.chars().count(), at, f), (1 + BEFORE + 1 + AFTER, 3 + BEFORE * 3, "ẞ".into()));
        assert!(s.starts_with("…长") && s.ends_with("尾…"));
        // One small letter would be two of them, or one with other bytes.
        assert_eq!(show("K", "İİ\u{212a}x").unwrap(), ("İİ\u{212a}x".into(), 4, "\u{212a}".into()));
        assert_eq!(show("x", "\u{1b}[31m\u{202e}x").map(|s| s.2), Some("x".into()));
        assert!(show("a", "").is_none() && show("abc", "ab").is_none());
    }
    #[test]
    fn turns_have_the_numbers_of_litemiyu() {
        let d = place("turns");
        let (again, stop) = (r#"{"k":"resume","at":1}"#, r#"{"k":"end","reason":"restarted","at":1}"#);
        let lines = [&u("一"), &a("答一"), END, "", r#"{"k":"model","model":"m"}"#, &u("二"), "not json", &u("插话"), &a("答二"), stop, again, &a("接着二"), END, r#"{"k":"compact","upto":3,"trigger":"auto"}"#, r#"{"k":"compact","upto":3,"trigger":"manual"}"#, &u("三"), r#"{"k":"compact","upto":3,"trigger":"manual"}"#, &a("答三")];
        let s = session(&d, "s", &lines);
        for (q, turn) in [("答一", 1), ("插话", 6), ("答二", 6), ("接着", 6), ("答三", 16)] { assert_eq!(find(&s, q).unwrap().turn, Some(turn), "{q}"); }
        // LiteMiyu itself was asked about these lines, with `_litemiyu/session/spoken` and `session/load`.
        let lines = [&u("甲一"), &a("乙一"), END, "", r#"{"k":"model","model":"m","at":1}"#, &u("甲二"), "not json", &u("甲三"), &a("乙二"), stop, again, &a("乙三"), END, r#"{"k":"compact","upto":3,"trigger":"auto"}"#, r#"{"k":"compact","upto":3,"trigger":"manual"}"#, &u("甲四"), &a("乙四"), END, &u("撤掉"), &a("撤掉"), END, r#"{"k":"withdraw","skip":[[18,21]],"at":1}"#, r#"{"k":"user","text":"块","typed":"甲五"}"#, &a("乙五"), r#"{"k":"end","reason":"interrupted"}"#, r#"{"k":"user","text":"回报","job":"j1","title":"t","reason":"done"}"#, &a("乙六"), END, r#"{"k":"user","text":"看","images":[]}"#, &a("乙七"), r#"{"k":"end","reason":"error"}"#];
        let s = session(&d, "s", &lines);
        for (q, turn) in [("甲一", 1), ("乙一", 1), ("甲二", 6), ("甲三", 6), ("乙二", 6), ("乙三", 6), ("甲四", 16), ("乙四", 16), ("甲五", 23), ("乙五", 23), ("乙六", 26), ("看", 29), ("乙七", 29)] { assert_eq!(find(&s, q).unwrap().turn, Some(turn), "{q}"); }
        assert_eq!(find(&s, "撤掉"), None);
        let s = session(&d, "none", &[&a("孤单")]);
        assert_eq!(short(&s, "孤单"), Some((None, false, 0)));
        let s = session(&d, "late", &[&a("开头"), &u("后来")]);
        assert_eq!(short(&s, "开头"), Some((Some(2), false, 0)));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn what_was_taken_back_does_not_count() {
        let d = place("undone");
        let (one, two) = ([u("词 甲"), a("词 乙")], [u("词 丙"), a("词 丁")]);
        let mut v = vec![&one[0][..], &one[1], END, &two[0], &two[1], END];
        let s = session(&d, "s", &v);
        assert_eq!(short(&s, "词"), Some((Some(4), false, 3)));
        v.push(r#"{"k":"withdraw","skip":[[3,6]],"at":1}"#);
        let s = session(&d, "s", &v);
        assert_eq!((short(&s, "词"), short(&s, "丁")), (Some((Some(1), false, 1)), None));
        // Said once more, and then the first turn is taken back too. A turn whose end is taken back goes on.
        let new = u("词 戊");
        v.extend([&new[..], r#"{"k":"withdraw","skip":[[0,3]]}"#]);
        let s = session(&d, "s", &v);
        assert_eq!((short(&s, "词"), short(&s, "乙")), (Some((Some(8), true, 0)), None));
        // One that's wrong takes nothing back, and an old one that was never settled isn't known.
        for skip in ["[[0,3],[4]]", "[[0,1.5]]", "[[-1,3]]", "3", "[0,3]"] { let s = session(&d, "s", &[&one[0], &one[1], END, &format!("{{\"k\":\"withdraw\",\"skip\":{skip}}}")]); assert_eq!(short(&s, "词"), Some((Some(1), false, 1)), "{skip}"); }
        let s = session(&d, "s", &[&one[0], r#"{"k":"withdraw","skip":[[0,18446744073709551615]]}"#, &one[1]]);
        assert_eq!(short(&s, "词"), Some((None, false, 0)));
        assert_eq!(find(&session(&d, "s", &[&one[0], r#"{"k":"revert","n":1}"#]), "词"), None);
        assert!(find(&session(&d, "s", &[&one[0], r#"{"k":"revert","n":1}"#, r#"{"k":"unrevert"}"#]), "词").is_some());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_what_people_have_said() {
        let d = place("said");
        let no = [r#"{"k":"user","text":"词","job":"j1","title":"词"}"#, r#"{"k":"user","text":"词","from":"x","title":"词"}"#, r#"{"k":"user","text":"词","peer":"x"}"#, r#"{"k":"user","text":"词","woke":"w"}"#, r#"{"k":"user","text":"词","cut":true}"#, r#"{"k":"cut","text":"词"}"#, r#"{"k":"tool","id":"1","output":"词"}"#, r#"{"k":"assistant","reasoning":"词"}"#, r#"{"k":"assistant","text":null,"kept":{"text":"词"}}"#, r#"{"k":"assistant","text":["词"]}"#, r#"{"k":"compact","summary":"词"}"#, r#"{"k":"note","text":"词"}"#, r#"{"k":"users","text":"词"}"#, r#"{"text":"词","k":"user"}"#, r#"{"k":"user","text":"看\n[词]","images":[{"name":"词"}]}"#, r#"{"k":"user","text":"词","typed":"/loop"}"#, r#"{"k":"user","text":"词","shell":"ls","output":"词"}"#];
        for l in no { assert_eq!(find(&session(&d, "s", &[l]), "词"), None, "{l}"); }
        for l in [r#"{"k":"user","text":"块","typed":"/loop 词"}"#, r#"{"k":"user","text":"块","typed":"词","woke":"w"}"#, r#"{"k":"user","text":"块","woke":"w","typed":"词"}"#, r#"{"k":"user","text":"块","shell":"echo 词","output":""}"#, r#"{"k":"user","text":"[词] 看\n[词]","images":[{"name":"词"}]}"#] { assert_eq!(short(&session(&d, "s", &[l]), "词"), Some((Some(1), true, 0)), "{l}"); assert_eq!(find(&session(&d, "s", &[l]), "块"), None); }
        // Someone else's session.
        let s = session(&d, "s", &[&u("词")]);
        for (m, on) in [(r#"{"id":"s","parent":"x"}"#, false), (r#"{"id":"s","parent":""}"#, true), (r#"{"id":"s"}"#, true), ("{", true)] { std::fs::write(s.join("meta.json"), m).unwrap(); assert_eq!(find(&s, "词").is_some(), on, "{m}"); }
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn broken_files_do_no_harm() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let d = place("broken");
        let one = u("词");
        let s = session(&d, "a", &["", "{", r#"{"k":"user","te{"k":"user","text":"词"}"#, r#"{"k":"user","text":"\ud800词"}"#, r#"{"k":"user","text":"词""#, "[]", "null", "\u{feff}{}", &one]);
        assert_eq!(short(&s, "词"), Some((Some(9), true, 0)));
        // Bytes that are no text, and half a line at the end. A whole one without a line break counts.
        let raw = |b: &[u8]| { std::fs::write(s.join("log.jsonl"), b).unwrap(); short(&s, "词") };
        assert_eq!(raw(&[b"{\"k\":\"user\",\"text\":\"\xff", one.as_bytes(), b"\n", one.as_bytes(), b"\n", &one.as_bytes()[..one.len() - 9]].concat()), Some((Some(2), true, 0)));
        assert_eq!((raw(one.as_bytes()), raw(&one.as_bytes()[..14]), raw(b""), raw(&[0; 100])), (Some((Some(1), true, 0)), None, None, None));
        raw(one.as_bytes());
        symlink(&s, d.join("link")).unwrap();
        for n in ["b", "c", "e", "f"] { std::fs::create_dir(d.join(n)).unwrap(); }
        symlink(s.join("log.jsonl"), d.join("b/log.jsonl")).unwrap();
        std::fs::create_dir(d.join("c/log.jsonl")).unwrap();
        let pipe = std::ffi::CString::new(d.join("e/log.jsonl").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(pipe.as_ptr(), 0o600) }, 0);
        std::fs::write(d.join("f/log.jsonl"), &one).unwrap();
        std::fs::set_permissions(d.join("f/log.jsonl"), std::fs::Permissions::from_mode(0)).unwrap();
        std::fs::write(d.join("file"), &one).unwrap();
        let mut f = Search::at(Some(d.clone()), None);
        f.ask("词", ["none", "", "..", "../x", "/", ".", "link", "b", "c", "e", "f", "file", "a\0b", "a"].map(String::from).into());
        wait(&mut f);
        assert_eq!(f.hits.iter().map(|h| &h.session[..]).filter(|s| *s != "f" || unsafe { libc::geteuid() } != 0).collect::<Vec<_>>(), ["a"]);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn long_lines_are_passed_over() {
        let d = place("long");
        let (much, more) = ("词 ".repeat(3 << 20), "x".repeat(BLOCK - 40));
        let tool = format!("{{\"k\":\"tool\",\"output\":\"{much}\"}}");
        // Said by the user, but more than is taken in: it begins a turn all the same.
        let huge = u(&much);
        let s = session(&d, "s", &[&tool, &huge, &a("答"), END, &a(&more), &u("词"), &tool]);
        assert!(huge.len() as u64 > LONG);
        assert_eq!((short(&s, "词"), short(&s, "答")), (Some((Some(6), true, 0)), Some((Some(2), false, 0))));
        // Wherever the blocks end.
        for n in 0..40 { let s = session(&d, "s", &[&a(&"x".repeat(BLOCK - 160 + n)), &u("词"), &a("词 二")]); assert_eq!(short(&s, "词"), Some((Some(2), false, 1)), "{n}"); }
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn only_the_last_question_is_answered() {
        let d = place("ask");
        let ids: Vec<String> = (0..60).map(|i| format!("s{i}")).collect();
        for (i, id) in ids.iter().enumerate() { session(&d, id, &[&u(&format!("都有 {}", if i % 2 == 0 { "偶" } else { "奇" })), &a(&"字".repeat(5000))]); }
        let mut s = Search::at(Some(d.clone()), Some(Waker::idle()));
        for _ in 0..50 { s.ask("奇", ids.clone()); assert!(s.busy && s.hits.is_empty()); }
        s.ask("偶 都", ids.clone());
        assert!(Arc::strong_count(&s.shared) <= 3);
        wait(&mut s);
        assert_eq!(s.hits.iter().map(|h| h.session.clone()).collect::<Vec<_>>(), ids.iter().step_by(2).cloned().collect::<Vec<_>>());
        assert!(!s.take() && s.hits.iter().all(|h| h.mine && &h.text[h.at.clone()] == "偶"));
        // One that says nothing asks nothing, and nothing comes after it's stopped.
        s.ask(" \n", ids.clone());
        assert!(!s.busy && s.hits.is_empty() && !s.take());
        s.ask("都有", ids.clone());
        s.stop();
        let t = Instant::now();
        while Arc::strong_count(&s.shared) > 1 { std::thread::sleep(Duration::from_millis(1)); assert!(t.elapsed() < Duration::from_secs(20)); }
        assert!(!s.take() && !s.busy && s.hits.is_empty());
        // It can be asked again, also when nobody waits for the answer.
        s.ask("都有", ids[..1].to_vec());
        wait(&mut s);
        assert_eq!(s.hits.len(), 1);
        s.ask("都有", ids);
        let left = Arc::downgrade(&s.shared);
        drop(s);
        while left.strong_count() > 0 { std::thread::sleep(Duration::from_millis(1)); assert!(t.elapsed() < Duration::from_secs(20)); }
        std::fs::remove_dir_all(d).unwrap();
    }
    /// How long it takes in the sessions under SEARCH_IN, and nowhere without it. Only numbers are printed.
    #[test]
    #[ignore]
    fn how_long_it_takes() {
        // Nobody's own sessions are read unless they're named.
        let Some(at) = std::env::var_os("SEARCH_IN").map(PathBuf::from) else { return };
        let mut all: Vec<_> = std::fs::read_dir(&at).unwrap().flatten().filter_map(|e| { let m = e.path().join("log.jsonl").metadata().ok()?; Some((m.modified().ok()?, m.len(), e.file_name().into_string().ok()?)) }).collect();
        all.sort_by(|a, b| b.cmp(a));
        println!("{} files, {} bytes", all.len(), all.iter().map(|a| a.1).sum::<u64>());
        let peak = || std::fs::read_to_string("/proc/self/status").unwrap().lines().find_map(|l| l.strip_prefix("VmHWM:")?.trim().strip_suffix(" kB")?.parse::<u64>().ok()).unwrap();
        for q in ["的", "的", "e", "qzxvkj没有这个"] {
            std::fs::write("/proc/self/clear_refs", "5").ok();
            let (mut s, before, t, mut first) = (Search::at(Some(at.clone()), None), peak(), Instant::now(), None);
            s.ask(q, all.iter().map(|a| a.2.clone()).collect());
            while s.busy { if s.take() && first.is_none() { first = Some(t.elapsed()); } std::thread::sleep(Duration::from_micros(200)); }
            println!("{} sessions, {} messages, first {:.1} ms, all {:.1} ms, peak +{} kB", s.hits.len(), s.hits.iter().map(|h| h.more as usize + 1).sum::<usize>(), first.unwrap().as_secs_f64() * 1000.0, t.elapsed().as_secs_f64() * 1000.0, peak() - before);
        }
    }
}
