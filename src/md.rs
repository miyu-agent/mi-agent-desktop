//! Answers are written in Markdown. This says what's in them, also while they're still being written.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Mark { pub bold: bool, pub code: bool, pub gone: bool, /** Which of the links, from 1. */ pub link: u16 }
/// A text with marks on parts of it, in order and without gaps.
#[derive(Clone, PartialEq, Debug, Default, Hash)]
pub struct Words { pub text: String, pub marks: Vec<(Range<usize>, Mark)>, pub links: Vec<String> }
impl Words {
    fn push(&mut self, s: &str, m: Mark) {
        if s.is_empty() { return; }
        let from = self.text.len();
        self.text += s;
        if let Some(l) = self.marks.last_mut().filter(|l| l.1 == m) { l.0.end = self.text.len(); } else { self.marks.push((from..self.text.len(), m)); }
    }
}
impl Words {
    /// This as the name of what's in the other one.
    pub fn before(&self, o: &Words) -> Words {
        let mut w = Words::default();
        w.push(&self.text, Mark { bold: true, ..Mark::default() });
        w.push("：", Mark { bold: true, ..Mark::default() });
        for (r, m) in &o.marks { w.push(&o.text[r.clone()], *m); }
        w.links = o.links.clone();
        w
    }
}
#[derive(Clone, PartialEq, Debug, Hash)]
pub enum Sign { Dot, Number(u32), Box(bool) }
#[derive(Clone, PartialEq, Debug, Hash)]
pub enum Block { Title(u8, Words), Text(Words), Code { lang: String, text: String }, List(Vec<(Sign, Vec<Block>)>), /** Pictures that stand by themselves: what each is of, and where it is. */ Pics(Vec<(String, String)>), Quote(Vec<Block>), Table { head: Vec<Words>, rows: Vec<Vec<Words>>, /** Which columns are at the right. */ end: Vec<bool> }, Line }

fn indent(l: &str) -> usize { l.bytes().take_while(|b| *b == b' ' || *b == b'\t').map(|b| if b == b'\t' { 4 } else { 1 }).sum() }
/// Without so many columns of space in front.
fn cut(l: &str, by: usize) -> &str { let (mut n, mut at) = (0, 0); for b in l.bytes() { if n >= by || b != b' ' && b != b'\t' { break; } n += if b == b'\t' { 4 } else { 1 }; at += 1; } &l[at..] }
/// The sign before something in a list, and how far what belongs to it is indented.
fn item(l: &str) -> Option<(Sign, usize, &str)> {
    let (i, t) = (indent(l), l.trim_start());
    if let Some(r) = t.strip_prefix(['-', '*', '+', '•']).filter(|r| r.is_empty() || r.starts_with([' ', '\t'])) {
        let r = r.trim_start();
        for (s, on) in [("[ ] ", false), ("[x] ", true), ("[X] ", true)] { if let Some(r) = r.strip_prefix(s) { return Some((Sign::Box(on), i + 2, r)); } }
        return Some((Sign::Dot, i + 2, r));
    }
    let n = t.bytes().take_while(u8::is_ascii_digit).count();
    let r = t.get(n..)?.strip_prefix(['.', ')']).filter(|r| r.is_empty() || r.starts_with(' '))?;
    (1..=9).contains(&n).then(|| (Sign::Number(t[..n].parse().unwrap_or(1)), i + n + 2, r.trim_start()))
}
fn fence(l: &str) -> Option<(&str, &str)> { let t = l.trim_start(); let c = t.chars().next().filter(|c| matches!(c, '`' | '~'))?; let n = t.chars().take_while(|x| *x == c).count(); (n >= 3 && !(c == '`' && t[n..].contains('`'))).then(|| (&t[..n], t[n..].trim())) }
fn is_line(l: &str) -> bool { let t = l.trim(); ['-', '*', '_'].iter().any(|c| t.chars().filter(|x| x == c).count() >= 3 && t.chars().all(|x| x == *c || x == ' ')) }
fn title(l: &str) -> Option<(u8, &str)> { let t = l.trim_start(); let n = t.bytes().take_while(|b| *b == b'#').count(); ((1..=6).contains(&n) && t[n..].starts_with(' ')).then(|| (n as u8, { let t = t[n..].trim(); let c = t.trim_end_matches('#'); if c.is_empty() || c.ends_with(' ') { c.trim_end() } else { t } })) }
fn cells(l: &str) -> Vec<String> {
    let t = l.trim();
    let t = t.strip_prefix('|').unwrap_or(t);
    let (mut out, mut one, mut code) = (vec![], String::new(), false);
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() { match c { '\\' if it.peek() == Some(&'|') => { one.push('|'); it.next(); } '`' => { code ^= true; one.push(c); } '|' if !code => out.push(std::mem::take(&mut one)), _ => one.push(c) } }
    if !one.trim().is_empty() { out.push(one); }
    out.iter().map(|s| s.trim().to_owned()).collect()
}
fn is_rule(l: &str) -> bool { l.contains('-') && l.contains('|') && l.chars().all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t')) }

/// What's in a text. Lists and quotes hold others, though not for ever.
pub fn read(s: &str) -> Vec<Block> { blocks(&s.lines().collect::<Vec<_>>(), 0) }
const DEEP: u8 = 8;
fn blocks(v: &[&str], deep: u8) -> Vec<Block> {
    let (mut out, mut i) = (vec![], 0);
    while i < v.len() {
        let l = v[i];
        if l.trim().is_empty() { i += 1; continue; }
        if let Some((f, lang)) = fence(l) {
            let by = indent(l);
            let end = v[i + 1..].iter().position(|l| fence(l).is_some_and(|(g, r)| g.len() >= f.len() && g[..1] == f[..1] && r.is_empty())).map_or(v.len(), |n| i + 1 + n);
            out.push(Block::Code { lang: lang.split([' ', ',', '{']).next().unwrap_or_default().into(), text: v[i + 1..end].iter().map(|l| cut(l, by)).collect::<Vec<_>>().join("\n") });
            i = end + 1;
            continue;
        }
        if let Some((n, t)) = title(l) { out.push(Block::Title(n, words(t))); i += 1; continue; }
        if is_line(l) { out.push(Block::Line); i += 1; continue; }
        if l.trim_start().starts_with('>') && deep < DEEP {
            let n = v[i..].iter().take_while(|l| l.trim_start().starts_with('>')).count();
            let inner: Vec<&str> = v[i..i + n].iter().map(|l| { let t = &l.trim_start()[1..]; t.strip_prefix(' ').unwrap_or(t) }).collect();
            out.push(Block::Quote(blocks(&inner, deep + 1)));
            i += n;
            continue;
        }
        if l.contains('|') && v.get(i + 1).is_some_and(|r| is_rule(r)) {
            let end: Vec<bool> = cells(v[i + 1]).iter().map(|c| c.ends_with(':') && !c.starts_with(':')).collect();
            let n = v[i + 2..].iter().take_while(|l| l.contains('|')).count();
            out.push(Block::Table { head: cells(l).iter().map(|c| words(c)).collect(), rows: v[i + 2..i + 2 + n].iter().map(|l| cells(l).iter().map(|c| words(c)).collect()).collect(), end });
            i += 2 + n;
            continue;
        }
        if let Some((s, ..)) = item(l) && deep < DEEP {
            let (mut list, numbered) = (vec![], matches!(s, Sign::Number(_)));
            let base = indent(l);
            while let Some((s, by, first)) = v.get(i).and_then(|l| item(l)).filter(|(s, _, _)| indent(v[i]) < base + 2 && matches!(s, Sign::Number(_)) == numbered && !is_line(v[i])) {
                let mut inner = vec![first];
                i += 1;
                while let Some(l) = v.get(i) {
                    let empty = l.trim().is_empty();
                    // After an empty line only what's indented still belongs to it.
                    let on = if empty { v[i + 1..].iter().find(|l| !l.trim().is_empty()).is_some_and(|l| indent(l) >= by.min(base + 2)) } else if indent(l) >= by.min(base + 2) { true } else { !v[i - 1].trim().is_empty() && item(l).is_none() && title(l).is_none() && fence(l).is_none() && !l.trim_start().starts_with('>') && !is_line(l) };
                    if !on { break; }
                    inner.push(cut(l, by));
                    i += 1;
                }
                list.push((s, blocks(&inner, deep + 1)));
                // An empty line between two of them changes nothing.
                let next = v[i..].iter().take_while(|l| l.trim().is_empty()).count();
                if v.get(i + next).and_then(|l| item(l)).is_some_and(|(s, _, _)| matches!(s, Sign::Number(_)) == numbered && indent(v[i + next]) < base + 2) { i += next; }
            }
            out.push(Block::List(list));
            continue;
        }
        let mut n = 1;
        while let Some(l) = v.get(i + n) { if l.trim().is_empty() || fence(l).is_some() || title(l).is_some() || is_line(l) || l.trim_start().starts_with('>') && deep < DEEP || item(l).is_some() && deep < DEEP { break; } n += 1; }
        // People who write Chinese and English alike break lines where they want them.
        let t = v[i..i + n].iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
        out.push(pics(&t).map_or_else(|| Block::Text(words(&t)), Block::Pics));
        i += n;
    }
    out
}

/// The pictures in a paragraph, if there's nothing else in it.
fn pics(s: &str) -> Option<Vec<(String, String)>> {
    let (mut v, mut t) = (vec![], s.trim());
    while !t.is_empty() { let (name, to, n) = link(t.strip_prefix('!').filter(|r| r.starts_with('['))?)?; v.push((words(name).text, to.to_owned())); t = t[1 + n..].trim_start(); }
    (!v.is_empty()).then_some(v)
}
/// The marks in a paragraph. One that isn't closed stays as it was written.
pub fn words(s: &str) -> Words { let mut w = Words::default(); inline(s, Mark::default(), &mut w, 0); w }
fn inline(s: &str, m: Mark, w: &mut Words, deep: u8) {
    let (mut i, mut from) = (0, 0);
    let b = s.as_bytes();
    // Signs that nothing closes from here on. Without that a long text full of them takes for ever.
    let mut open: Vec<(u8, usize)> = vec![];
    let closes = s.rfind(']').unwrap_or(0);
    macro_rules! flush { () => { w.push(&s[from..i], m) } }
    while i < b.len() {
        let rest = &s[i..];
        match b[i] {
            b'\\' if b.get(i + 1).is_some_and(u8::is_ascii_punctuation) => { flush!(); from = i + 1; i += 2; continue; }
            b'`' => {
                let n = rest.bytes().take_while(|b| *b == b'`').count();
                let mark = &rest[..n];
                let mut at = n;
                let end = if open.contains(&(b'`', n)) { None } else { loop { let Some(j) = rest[at..].find(mark) else { break None }; let j = at + j; let more = rest[j..].bytes().take_while(|b| *b == b'`').count(); if more == n { break Some(j); } at = j + more; } };
                if let Some(j) = end {
                    flush!();
                    let t = &rest[n..j];
                    let t = if t.len() > 2 && t.starts_with(' ') && t.ends_with(' ') { &t[1..t.len() - 1] } else { t };
                    w.push(t, Mark { code: true, ..m });
                    i += j + n;
                    from = i;
                } else { open.push((b'`', n)); i += n; }
                continue;
            }
            b'*' | b'_' | b'~' if deep < DEEP => {
                let c = b[i];
                let n = rest.bytes().take_while(|b| *b == c).count();
                let k = if c == b'~' { if n == 2 { 2 } else { 0 } } else if n >= 2 { 2 } else { 1 };
                let after = rest[n..].chars().next();
                // In the middle of a word `_` is only that.
                let inside = c == b'_' && s[..i].chars().next_back().is_some_and(char::is_alphanumeric);
                if k > 0 && after.is_some_and(|a| !a.is_whitespace()) && !inside && !open.contains(&(c, k)) {
                    let mark = &rest[..k];
                    let mut at = k;
                    let end = loop {
                        let Some(j) = rest[at..].find(mark) else { break None };
                        let j = at + j;
                        let run = rest[j..].bytes().take_while(|b| *b == c).count();
                        let before = rest[..j].chars().next_back().is_some_and(|a| !a.is_whitespace());
                        if before && (run >= k && (k == 2 || run != 2)) && j > k { break Some(if k == 2 && run > 2 { j + run - 2 } else { j }); }
                        at = j + run;
                    };
                    if let Some(j) = end {
                        flush!();
                        // Letters aren't slanted here, so what would be is only made bold where that says something.
                        inline(&rest[k..j], if c == b'~' { Mark { gone: true, ..m } } else { Mark { bold: m.bold || k == 2 || deep == 0, ..m } }, w, deep + 1);
                        i += j + k;
                        from = i;
                        continue;
                    }
                    open.push((c, k));
                }
                i += n;
                continue;
            }
            b'!' if b.get(i + 1) == Some(&b'[') && link(&rest[1..]).is_some() => { flush!(); i += 1; from = i; continue; }
            b'[' if m.link == 0 && deep < DEEP && closes > i => if let Some((name, to, n)) = link(rest) {
                flush!();
                w.links.push(to.into());
                inline(if name.is_empty() { to } else { name }, Mark { link: w.links.len().min(u16::MAX as usize) as u16, ..m }, w, deep + 1);
                i += n;
                from = i;
                continue;
            },
            b'<' if m.link == 0 => if let Some(n) = rest.find('>').filter(|n| is_far(&rest[1..*n]) && !rest[..*n].contains(' ')) { flush!(); address(&rest[1..n], m, w); i += n + 1; from = i; continue; } else if let Some(n) = ["<br>", "<br/>", "<br />"].iter().find(|t| rest.starts_with(**t)) { flush!(); w.push("\n", m); i += n.len(); from = i; continue; },
            b'h' if m.link == 0 && is_far(rest) && !s[..i].chars().next_back().is_some_and(char::is_alphanumeric) => {
                let n = rest.find(|c: char| c.is_whitespace() || !c.is_ascii() || matches!(c, '<' | '>' | '"' | '`' | '|')).unwrap_or(rest.len());
                let mut u = rest[..n].trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '*', '_']);
                while u.ends_with(')') && u.matches(')').count() > u.matches('(').count() { u = &u[..u.len() - 1]; }
                flush!();
                address(u, m, w);
                i += u.len();
                from = i;
                continue;
            }
            _ => {}
        }
        i += rest.chars().next().map_or(1, char::len_utf8);
    }
    flush!();
}
fn is_far(s: &str) -> bool { ["https://", "http://"].iter().any(|p| s.strip_prefix(p).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '['))) }
fn address(u: &str, m: Mark, w: &mut Words) { w.links.push(u.into()); let link = w.links.len().min(u16::MAX as usize) as u16; w.push(u, Mark { link, ..m }); }
/// A name in brackets and where it leads to, and how long that is.
fn link(s: &str) -> Option<(&str, &str, usize)> {
    let mut open = 0;
    let end = s.char_indices().take(2000).find(|(i, c)| { match c { '[' => open += 1, ']' => open -= 1, _ => {} } *i > 0 && open == 0 })?.0;
    let r = s[end + 1..].strip_prefix('(')?;
    let mut open = 1;
    let n = r.char_indices().take(4000).find(|(_, c)| { match c { '(' => open += 1, ')' => open -= 1, '\n' => open = -99, _ => {} } open <= 0 }).filter(|_| open == 0)?.0;
    let to = r[..n].trim();
    let to = to.split_once(" \"").map_or(to, |t| t.0).trim_matches(['<', '>']);
    (!to.is_empty()).then_some((&s[1..end], to, end + 1 + 1 + n + 1))
}

/// What a piece of code is, for its colour.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tint { Plain, Word, Text, Number, Note, Call }
const WORDS: &str = " abstract and as assert async await begin bool break case catch char class const continue crate def default defer del delete do done double elif else elsif end enum esac except export extends extern false fi final finally float fn for from func function global go goto if impl implements import in include inline instanceof int interface is lambda let local long loop macro match mod module move mut namespace new nil none None not null nullptr or override package pass private protected pub public raise ref require return select self Self short signed sizeof static struct super switch template then this throw trait true True False try type typedef typeof undefined union unless unsafe unsigned until use using var virtual void where while with yield echo exit set unset sudo ";
const SQL: &str = " select from where and or not null insert into values update set delete create table index view drop alter add column primary key foreign references join left right inner outer full on as order by group having limit offset union all distinct exists in is like between case when then else end begin commit rollback with if replace unique default constraint publication subscription database schema grant revoke to for tables ";
/// Cuts code into pieces that have one colour each. It knows no language, only what most of them have in common.
pub fn tint(lang: &str, s: &str) -> Vec<(Range<usize>, Tint)> {
    let l = lang.to_ascii_lowercase();
    let mut out: Vec<(Range<usize>, Tint)> = vec![];
    let mut put = |r: Range<usize>, t: Tint| { if r.is_empty() { return; } if let Some(o) = out.last_mut().filter(|o| o.1 == t) { o.0.end = r.end; } else { out.push((r, t)); } };
    if matches!(l.as_str(), "" | "text" | "txt" | "plain" | "plaintext" | "markdown" | "md" | "console" | "output") { put(0..s.len(), Tint::Plain); return out; }
    if matches!(l.as_str(), "diff" | "patch") { let mut at = 0; for p in s.split_inclusive('\n') { put(at..at + p.len(), if p.starts_with('+') { Tint::Text } else if p.starts_with('-') { Tint::Number } else if p.starts_with("@@") { Tint::Word } else { Tint::Plain }); at += p.len(); } return out; }
    let hash = !matches!(l.as_str(), "c" | "cpp" | "c++" | "h" | "hpp" | "rust" | "rs" | "js" | "ts" | "javascript" | "typescript" | "jsx" | "tsx" | "java" | "go" | "kotlin" | "swift" | "css" | "scss" | "html" | "xml" | "svg" | "json" | "kdl" | "csharp" | "cs" | "php" | "zig" | "dart");
    let sql = matches!(l.as_str(), "sql" | "mysql" | "postgresql" | "sqlite" | "psql");
    let dash = sql || matches!(l.as_str(), "sql" | "lua" | "haskell" | "hs");
    let slash = !hash || matches!(l.as_str(), "php");
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        let (r, c) = (&s[i..], b[i]);
        let line = || r.find('\n').unwrap_or(r.len());
        let alone = i == 0 || b[i - 1].is_ascii_whitespace();
        let n = if hash && c == b'#' && alone || slash && r.starts_with("//") && (i == 0 || b[i - 1] != b':') || dash && r.starts_with("--") { let n = line(); put(i..i + n, Tint::Note); n }
        else if slash && r.starts_with("/*") || r.starts_with("<!--") { let n = if c == b'/' { r[2..].find("*/").map_or(r.len(), |n| n + 4) } else { r.find("-->").map_or(r.len(), |n| n + 3) }; put(i..i + n, Tint::Note); n }
        else if matches!(c, b'"' | b'\'' | b'`') {
            // A lifetime and an apostrophe open nothing.
            let long = c != b'`' && r.len() > 2 && b[i + 1] == c && b[i + 2] == c;
            let end = if long { r[3..].find(&r[..3]).map(|n| n + 6) } else { let mut j = 1; loop { match r.as_bytes().get(j) { None => break None, Some(b'\\') => j += 2, Some(b'\n') if c != b'`' => break None, Some(x) if *x == c => break Some(j + 1), _ => j += 1 } } };
            let word = c == b'\'' && (i > 0 && b[i - 1].is_ascii_alphanumeric() || matches!(l.as_str(), "rust" | "rs") && end.is_none_or(|n| n > 4 && !r[1..].starts_with('\\')));
            match end.filter(|_| !word) { Some(n) if s.is_char_boundary(i + n) => { put(i..i + n, Tint::Text); n } _ => { put(i..i + 1, Tint::Plain); 1 } }
        }
        else if c.is_ascii_digit() { let n = r.bytes().take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_')).count(); put(i..i + n, Tint::Number); n }
        else if c.is_ascii_alphabetic() || c == b'_' || !c.is_ascii() {
            let n = r.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(r.len()).max(r.chars().next().unwrap().len_utf8());
            let w = &r[..n];
            let is = |w: &str| w.len() < 14 && WORDS.contains(&format!(" {w} "));
            put(i..i + n, if is(w) || sql && SQL.contains(&format!(" {} ", w.to_ascii_lowercase())) && w.is_ascii() { Tint::Word } else if r[n..].starts_with('(') || r[n..].starts_with("!(") { Tint::Call } else { Tint::Plain });
            n
        }
        else { put(i..i + 1, Tint::Plain); 1 };
        i += n;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn plain(w: &Words) -> String { w.marks.iter().map(|(r, m)| { let t = &w.text[r.clone()]; let t = if m.code { format!("`{t}`") } else { t.into() }; let t = if m.bold { format!("<b>{t}</b>") } else { t }; let t = if m.gone { format!("<s>{t}</s>") } else { t }; if m.link > 0 { format!("<{}|{t}>", w.links[m.link as usize - 1]) } else { t } }).collect() }
    fn show(v: &[Block]) -> String {
        v.iter().map(|b| match b {
            Block::Title(n, w) => format!("h{n} {}", plain(w)), Block::Text(w) => plain(w).replace('\n', "/"), Block::Code { lang, text } => format!("code {lang}: {}", text.replace('\n', "/")), Block::Line => "---".into(),
            Block::List(v) => format!("[{}]", v.iter().map(|(s, b)| format!("{} {}", match s { Sign::Dot => "-".into(), Sign::Number(n) => format!("{n}."), Sign::Box(on) => if *on { "x" } else { "o" }.into() }, show(b))).collect::<Vec<_>>().join("; ")),
            Block::Pics(v) => format!("pics {v:?}"),
            Block::Quote(b) => format!("> {}", show(b)), Block::Table { head, rows, end } => format!("table {} / {} {end:?}", head.iter().map(plain).collect::<Vec<_>>().join(","), rows.iter().map(|r| r.iter().map(plain).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join(" / ")),
        }).collect::<Vec<_>>().join(" | ")
    }
    fn is(s: &str, want: &str) { assert_eq!(show(&read(s)), want, "{s:?}"); }

    #[test]
    fn pictures_by_themselves() {
        is("![图 `a`](a.png)\n![](<b c.svg> \"x\")", "pics [(\"图 a\", \"a.png\"), (\"\", \"b c.svg\")]");
        is("看 ![图](a.png)", "看 <a.png|图>");
        is("- ![图](a.png)", "[- pics [(\"图\", \"a.png\")]]");
        is("![图](a.png", "![图](a.png");
    }
    #[test]
    fn long_texts_take_no_time() {
        let from = std::time::Instant::now();
        for (s, n) in [("**a ", 60_000), ("[a ", 60_000), ("`a``b ", 60_000), ("*a _b ", 60_000), ("a|b\n", 60_000)] { read(&s.repeat(n / s.len())); }
        assert!(from.elapsed().as_secs_f32() < 2.0, "{:?}", from.elapsed());
        assert_eq!(read("## 学习 C#\n\n# 一 ##"), [Block::Title(2, words("学习 C#")), Block::Title(1, words("一"))]);
    }
    #[test]
    fn blocks_are_told_apart() {
        is("## 顺序\n\n第一段\n接着\n\n---\n\n第二段", "h2 顺序 | 第一段/接着 | --- | 第二段");
        is("说明：\n```rust ignore\nfn a() {}\n\n  b\n```\n后面", "说明： | code rust: fn a() {}//  b | 后面");
        is("```\n还没写完\nx", "code : 还没写完/x");
        is("> 一\n> 二\n三", "> 一/二 | 三");
        is("| a | b |\n|---|--:|\n| `x|y` | 2 |\n| 3 \\| 4 |\n完", "table a,b / `x|y`,2 / 3 | 4 [false, true] | 完");
        is("", "");
        is("#不是标题\n# ", "#不是标题 | h1 ");
    }
    #[test]
    fn lists_hold_lists() {
        is("- 一\n- 二\n  - 里面\n    接着\n- 三", "[- 一; - 二 | [- 里面/接着]; - 三]");
        is("1. 一\n\n2. 二\n\n   第二段\n\n```\nx\n```", "[1. 一; 2. 二 | 第二段] | code : x");
        is("1. 改：\n   ```sh\n   ls\n   ```\n2. 完", "[1. 改： | code sh: ls; 2. 完]");
        is("- [ ] 没做\n- [x] 做了", "[o 没做; x 做了]");
        is("- 一\n1. 二", "[- 一] | [1. 二]");
        is("2026. 不\n-不是", "[2026. 不/-不是]");
        is("- a\n\n后面", "[- a] | 后面");
        is(&"- ".repeat(40), &show(&read(&"- ".repeat(40))));
    }
    #[test]
    fn marks_in_a_line() {
        is("用**逻辑复制**，在 `move.sh`。", "用<b>逻辑复制</b>，在 `move.sh`。");
        is("还没**写完", "还没**写完");
        is("还没`写完", "还没`写完");
        is("a_b_c 和 2 * 3 * 4", "a_b_c 和 2 * 3 * 4");
        is("~~旧~~ \\*星\\* ``a`b``", "<s>旧</s> *星* `a`b`");
        is("***都有*** **a `b*` c**", "<b>都有</b> <b>a </b><b>`b*`</b><b> c</b>");
        is("看 [文档](https://a.b/c_(d)) 和 https://x.y/z。", "看 <https://a.b/c_(d)|文档> 和 <https://x.y/z|https://x.y/z>。");
        is("(https://x.y/a) <https://q.r> ![图](p.png)", "(<https://x.y/a|https://x.y/a>) <https://q.r|https://q.r> <p.png|图>");
        is("[没有](", "[没有](");
        is("一<br>二", "一/二");
        assert!(words("").marks.is_empty());
    }
    /// Whatever an answer is while it's being written, nothing breaks.
    #[test]
    fn any_part_of_an_answer_can_be_read() {
        let s = "# 一\n\n**重** `码` [链](http://a) ~~x~~\n\n- 甲\n  1. 乙\n\n| a | b |\n|---|---|\n| 1 | **2** |\n\n```rust\nlet s = 'a: \"é\\\"\"; // 注\n```\n> 引\n";
        for i in (0..=s.len()).filter(|i| s.is_char_boundary(*i)) {
            fn check(v: &[Block]) { for b in v { match b { Block::Text(w) | Block::Title(_, w) => { let mut at = 0; for (r, _) in &w.marks { assert_eq!(r.start, at); at = r.end; } assert_eq!(at, w.text.len()); } Block::List(l) => l.iter().for_each(|i| check(&i.1)), Block::Quote(q) => check(q), Block::Code { lang, text } => { let mut at = 0; for (r, _) in tint(lang, text) { assert_eq!(r.start, at); at = r.end; } assert_eq!(at, text.len()); } _ => {} } } }
            check(&read(&s[..i]));
        }
    }
    #[test]
    fn code_has_colours() {
        let t = |l: &str, s: &str| tint(l, s).into_iter().filter(|p| p.1 != Tint::Plain).map(|(r, t)| (s[r].to_owned(), t)).collect::<Vec<_>>();
        assert_eq!(t("rust", "let a: &'a str = f(\"x\", 1); // 注"), [("let", Tint::Word), ("f", Tint::Call), ("\"x\"", Tint::Text), ("1", Tint::Number), ("// 注", Tint::Note)].map(|(a, b)| (a.to_owned(), b)));
        assert_eq!(t("sh", "curl http://a # b"), [("# b".to_owned(), Tint::Note)]);
        assert_eq!(t("", "let"), []);
    }
}
