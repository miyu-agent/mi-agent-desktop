//! Which language the window speaks. The texts are in the code in Chinese, and `english.rs` says what each is in English.
//!
//! `tr("…")` is a text, `tr!("{} 个文件", n)` one with something in it, and `zh!("…")` one that's kept as it is and goes through `tr` when it's shown.
//! In Chinese nothing is looked up. A text that `english.rs` doesn't have stays in Chinese, and the tests below say which those are.

use std::fmt::{Display, Write};
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tongue { Zh, En }
#[cfg(not(test))]
static ENGLISH: AtomicBool = AtomicBool::new(false);
#[cfg(not(test))]
pub fn set(t: Tongue) { ENGLISH.store(t == Tongue::En, Ordering::Relaxed); }
#[cfg(not(test))]
pub fn now() -> Tongue { if ENGLISH.load(Ordering::Relaxed) { Tongue::En } else { Tongue::Zh } }
// Tests run beside each other, and each speaks its own.
#[cfg(test)]
thread_local! { static SPOKEN: std::cell::Cell<Tongue> = const { std::cell::Cell::new(Tongue::Zh) }; }
#[cfg(test)]
pub fn set(t: Tongue) { SPOKEN.set(t); }
#[cfg(test)]
pub fn now() -> Tongue { SPOKEN.get() }
/// The one of the desktop, which is Chinese if that's any kind of Chinese, and English otherwise.
pub fn system() -> Tongue { of(|k| std::env::var(k).ok()) }
fn of(var: impl Fn(&str) -> Option<String>) -> Tongue { if ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| var(k).filter(|v| !v.is_empty())).is_some_and(|v| v.starts_with("zh")) { Tongue::Zh } else { Tongue::En } }

/// Where in `english::ALL` a Chinese text begins, where the English one does, and where that ends, in the order of the Chinese ones.
type Places = Vec<[u32; 3]>;
fn places(all: &str) -> Places {
    let mut at = 0;
    let ends: Vec<u32> = all.split_terminator('\0').map(|s| { at += s.len() as u32 + 1; at - 1 }).collect();
    let mut v: Places = ends.chunks_exact(2).scan(0, |from, e| { let p = [*from, e[0] + 1, e[1]]; *from = e[1] + 1; Some(p) }).collect();
    v.sort_unstable_by_key(|p| key(all, p));
    v
}
fn key<'a>(all: &'a str, p: &[u32; 3]) -> &'a str { &all[p[0] as usize..p[1] as usize - 1] }
/// What a text is in English, if anybody has said so.
fn english(zh: &str) -> Option<&'static str> {
    static PLACES: OnceLock<Places> = OnceLock::new();
    let all = crate::english::ALL;
    let v = PLACES.get_or_init(|| places(all));
    v.binary_search_by_key(&zh, |p| key(all, p)).ok().map(|i| &all[v[i][1] as usize..v[i][2] as usize])
}

/// A text in the language that's spoken now.
pub fn tr(zh: &'static str) -> &'static str { if now() == Tongue::Zh { zh } else { english(zh).unwrap_or(zh) } }
/// The same where Chinese has one word for things that English has several for: `删除` is what a button does, and `删除@file` what became of a file.
pub fn tr_as(zh: &'static str, sense: &str) -> &'static str { if now() == Tongue::Zh { zh } else { english(&format!("{zh}@{sense}")).unwrap_or_else(|| tr(zh)) } }
/// The same for one that was kept, and may as well be somebody else's: that one stays what it is.
pub fn known(s: &str) -> &str { if now() == Tongue::Zh { s } else { english(s).unwrap_or(s) } }

/// A text with these in it: `{}` is the next of them, `{0}` the first, and `{0|file|files}` one of two words, the first of them if the first is `1`.
pub fn fill(t: &str, args: &[&dyn Display]) -> String {
    let (mut out, mut rest, mut next) = (String::with_capacity(t.len() + 16), t, 0);
    while let Some((before, more)) = rest.split_once('{') {
        out += before;
        let Some((what, after)) = more.split_once('}') else { rest = more; break };
        rest = after;
        let mut parts = what.split('|');
        let n = parts.next().unwrap_or_default();
        let Some(a) = args.get(if n.is_empty() { next += 1; next - 1 } else { n.parse().unwrap_or(usize::MAX) }) else { continue };
        match (parts.next(), parts.next()) { (Some(one), Some(many)) => out += if a.to_string() == "1" { one } else { many }, _ => { write!(out, "{a}").ok(); } }
    }
    out + rest
}
/// A text with something in it, in the language that's spoken now.
macro_rules! tr_ { ($zh:literal $(, $arg:expr)* $(,)?) => { $crate::words::fill($crate::words::tr($zh), &[$(&$arg),*]) } }
/// A text that's kept in Chinese, and is said in English where it's shown.
macro_rules! zh_ { ($zh:literal) => { $zh } }
pub(crate) use {tr_ as tr, zh_ as zh};

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::{BTreeMap, BTreeSet};

    #[test]
    fn what_is_filled_in() {
        assert_eq!(fill("{} 个文件，{}", &[&3, &"好"]), "3 个文件，好");
        assert_eq!([1, 2].map(|n| fill("{0} {0|file|files} in {1}", &[&n, &"src"])), ["1 file in src", "2 files in src"]);
        assert_eq!((fill("{1}, {0}", &[&"a", &"{b}"]), fill("{", &[]), fill("{} {}", &[&1])), ("{b}, a".into(), String::new(), "1 ".into()));
    }
    #[test]
    fn which_language_the_desktop_has() {
        let is = |v: &[(&str, &str)]| of(|k| v.iter().find(|x| x.0 == k).map(|x| x.1.into()));
        assert_eq!([is(&[("LANG", "zh_CN.UTF-8")]), is(&[("LANG", "zh_TW")]), is(&[("LANG", "en_US.UTF-8")]), is(&[]), is(&[("LANG", "C")])], [Tongue::Zh, Tongue::Zh, Tongue::En, Tongue::En, Tongue::En]);
        assert_eq!([is(&[("LC_ALL", ""), ("LC_MESSAGES", "en_US"), ("LANG", "zh_CN")]), is(&[("LC_ALL", "zh_CN"), ("LANG", "de_DE")])], [Tongue::En, Tongue::Zh]);
    }
    #[test]
    fn texts_are_found() {
        let all = "乙\0b\0甲\0a\0丙\0c\0";
        let v = places(all);
        assert_eq!(v.iter().map(|p| (key(all, p), &all[p[1] as usize..p[2] as usize])).collect::<BTreeMap<_, _>>(), BTreeMap::from([("甲", "a"), ("乙", "b"), ("丙", "c")]));
        assert_eq!((english("取消"), english("没有这一句")), (Some("Cancel"), None));
    }

    /// A text in the sources: where it is, what it says, and whether it's in `tr` or `zh!`.
    struct Lit { at: String, text: String, how: Option<&'static str> }
    /// All of them outside of tests and remarks. It only has to read what's written here, and not all that Rust allows.
    fn lits(name: &str, s: &str) -> Vec<Lit> {
        let s = &s[..s.find("#[cfg(test)]\nmod ").unwrap_or(s.len())];
        let (b, mut i, mut v) = (s.as_bytes(), 0, vec![]);
        while i < b.len() {
            let rest = &s[i..];
            if rest.starts_with("//") { i += rest.find('\n').unwrap_or(rest.len()); }
            else if rest.starts_with("/*") { i += rest.find("*/").unwrap() + 2; }
            else if b[i] == b'\'' {
                let mut c = rest[1..].chars();
                let n = match c.next() { Some('\\') => rest[2..].find('\'').map(|_| rest[3..].find('\'').unwrap() + 4), Some(x) if c.next() == Some('\'') => Some(x.len_utf8() + 2), _ => None };
                i += n.unwrap_or(1);
            } else if let Some(n) = rest.strip_prefix('r').map(|r| r.len() - r.trim_start_matches('#').len()).filter(|n| rest[1 + n..].starts_with('"') && !s[..i].ends_with(|c: char| c.is_alphanumeric() || c == '_')) {
                let end = format!("\"{}", "#".repeat(n));
                let from = i + n + 2;
                let len = s[from..].find(&end).unwrap();
                v.push(Lit { at: String::new(), text: s[from..from + len].into(), how: None });
                i = from + len + end.len();
            } else if b[i] == b'"' {
                let mut j = i + 1;
                while b[j] != b'"' { j += if b[j] == b'\\' { 2 } else { 1 }; }
                let how = ["tr!(", "zh!(", "tr(", "tr_as("].into_iter().find(|h| s[..i].ends_with(h)).map(|h| h.trim_end_matches('('));
                v.push(Lit { at: format!("{name}:{}", s[..i].matches('\n').count() + 1), text: s[i + 1..j].replace("\\n", "\n").replace("\\\"", "\"").replace("\\\\", "\\"), how });
                i = j + 1;
            } else { i += rest.chars().next().unwrap().len_utf8(); }
        }
        v
    }
    fn sources() -> Vec<Lit> {
        fn go(d: &std::path::Path, v: &mut Vec<Lit>) {
            for f in std::fs::read_dir(d).unwrap().flatten().map(|f| f.path()) {
                if f.is_dir() { go(&f, v); } else if !f.ends_with("english.rs") && !f.ends_with("words.rs") { v.extend(lits(&f.file_name().unwrap().to_string_lossy(), &std::fs::read_to_string(&f).unwrap())); }
            }
        }
        let mut v = vec![];
        go(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut v);
        v
    }
    fn is_chinese(s: &str) -> bool { s.chars().any(|c| ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ff00}'..='\u{ffef}').contains(&c)) }
    fn table() -> BTreeMap<&'static str, &'static str> { let v: Vec<&str> = crate::english::ALL.split_terminator('\0').collect(); v.chunks_exact(2).map(|p| (p[0], p[1])).collect() }
    /// Which of the arguments are shown, and which one only chooses between two words.
    fn marks(t: &str) -> (BTreeSet<usize>, BTreeSet<usize>) {
        let (mut shown, mut chosen, mut next) = (BTreeSet::new(), BTreeSet::new(), 0);
        for p in t.split('{').skip(1) {
            let w = p.split_once('}').unwrap_or_else(|| panic!("a brace is open: {t}")).0;
            let n = w.split('|').next().unwrap();
            let i = if n.is_empty() { next += 1; next - 1 } else { n.parse().unwrap_or_else(|_| panic!("not a number: {t}")) };
            if w.contains('|') { assert_eq!(w.split('|').count(), 3, "two words belong there: {t}"); chosen.insert(i); } else { shown.insert(i); }
        }
        (shown, chosen)
    }
    /// Texts that aren't for people, or are mi's own and only looked for: where they are, and what's in them.
    const DATA: [(&str, &str); 21] = [
        ("settings.rs", "语言 / Language"), ("settings.rs", "中文"),
        ("say.rs", "后台命令完成"), ("say.rs", "子代理完成"), ("say.rs", "后台命令失败"), ("say.rs", "子代理出错"), ("desk.rs", "其他窗口"), ("talk.rs", "："), ("page.rs", "："), ("view.rs", "[图片"),
        // What pages are called, all of it. Nothing in there is shown.
        ("cards.rs", ""),
        // What the model is told.
        ("git.rs", "（后面省略）"), ("git.rs", "为下面的改动写一条 git 提交说明"), ("git.rs", "（还没有，用中文）"),
        // What git says.
        ("git.rs", "无法为数据签名"), ("git.rs", "无法写提交对象"),
        ("git.rs", "设备上没有空间"), ("git.rs", "超出磁盘限额"), ("git.rs", "权限不够"), ("git.rs", "只读文件系统"), ("git.rs", "文件已存在"),
    ];
    #[test]
    fn every_text_is_in_both_languages() {
        let (all, src) = (table(), sources());
        let mut wrong: Vec<String> = src.iter().filter(|l| l.how.is_some() && !all.contains_key(&*l.text)).map(|l| format!("{} isn't in english.rs: {:?}", l.at, l.text)).collect();
        wrong.extend(src.iter().filter(|l| l.how.is_none() && is_chinese(&l.text) && !DATA.iter().any(|d| l.at.starts_with(d.0) && l.text.contains(d.1))).map(|l| format!("{} goes without tr(): {:?}", l.at, l.text)));
        let used: BTreeSet<&str> = src.iter().filter(|l| l.how.is_some()).map(|l| &*l.text).collect();
        wrong.extend(all.keys().filter(|k| !used.contains(k.split('@').next().unwrap())).map(|k| format!("nobody uses {k:?}")));
        assert!(wrong.is_empty(), "{} texts:\n{}", wrong.len(), wrong.join("\n"));
    }
    #[test]
    fn both_say_the_same() {
        let all = table();
        assert_eq!(crate::english::ALL.split_terminator('\0').count(), all.len() * 2, "one is there twice");
        for (zh, en) in &all {
            let ((a, _), (b, by)) = (marks(zh), marks(en));
            assert!(a == b && by.is_subset(&a), "{zh:?} and {en:?} don't have the same in them");
            assert!(!is_chinese(en) && !en.contains(['!', '–', '—']) && en.ends_with('\n') == zh.ends_with('\n') && en.ends_with('…') == zh.ends_with('…'), "{en:?}");
        }
    }
}
