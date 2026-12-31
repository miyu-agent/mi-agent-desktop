//! Answers are written in Markdown. This says what's in them, also while they're still being written.

use std::ops::Range;

use crate::words::tr;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub struct Mark { pub bold: bool, pub code: bool, pub gone: bool, /** What's in it is a formula, in TeX. */ pub math: bool, /** Which of the links, from 1. */ pub link: u16 }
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
        w.push(tr("："), Mark { bold: true, ..Mark::default() });
        for (r, m) in &o.marks { w.push(&o.text[r.clone()], *m); }
        w.links = o.links.clone();
        w
    }
}
#[derive(Clone, PartialEq, Debug, Hash)]
pub enum Sign { Dot, Number(u32), Box(bool) }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Call { Note, Tip, Important, Warning, Caution }
impl Call {
    fn read(s: &str) -> Option<Call> { Some(match &*s.to_ascii_uppercase() { "NOTE" | "INFO" | "ABSTRACT" | "SUMMARY" | "QUOTE" | "EXAMPLE" | "TODO" => Call::Note, "TIP" | "HINT" | "SUCCESS" | "DONE" => Call::Tip, "IMPORTANT" | "QUESTION" | "HELP" => Call::Important, "WARNING" | "ATTENTION" => Call::Warning, "CAUTION" | "DANGER" | "ERROR" | "FAILURE" | "BUG" => Call::Caution, _ => return None }) }
}
#[derive(Clone, PartialEq, Debug, Hash)]
pub enum Block { Title(u8, Words), Text(Words), Code { lang: String, text: String, /** Its end has been written. */ done: bool }, /** A formula by itself, in TeX. */ Math { text: String, done: bool }, /** What's told apart from the rest: which sort it is, and its title. */ Call(Call, Words, Vec<Block>), /** What's only shown once it's unfolded. */ Fold(Words, Vec<Block>), /** What a sign in the text refers to. */ Foot(String, Words), List(Vec<(Sign, Vec<Block>)>), /** Pictures that stand by themselves: what each is of, and where it is. */ Pics(Vec<(String, String)>), Quote(Vec<Block>), Table { head: Vec<Words>, rows: Vec<Vec<Words>>, /** Which columns are at the right. */ end: Vec<bool> }, Line }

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
    let (mut out, mut one, mut i) = (vec![], String::new(), 0);
    let ticks = |s: &str| s.bytes().take_while(|b| *b == b'`').count();
    while let Some(c) = t[i..].chars().next() {
        let r = &t[i..];
        // A line in code is part of that, but only where the code has an end.
        let code = if c == '`' { let n = ticks(r); let mut at = n; loop { match r[at..].find('`') { Some(x) => { at += x; let m = ticks(&r[at..]); at += m; if m == n { break Some(at); } } None => break None } } } else { None };
        i += match (code, c) {
            (Some(n), _) => { one.push_str(&r[..n].replace("\\|", "|")); n }
            (None, '`') => { let n = ticks(r); one.push_str(&r[..n]); n }
            (None, '\\') if r[1..].starts_with('|') => { one.push('|'); 2 }
            (None, '\\') => { let n = 1 + r[1..].chars().next().map_or(0, char::len_utf8); one.push_str(&r[..n]); n }
            (None, '|') => { out.push(std::mem::take(&mut one)); 1 }
            _ => { one.push(c); c.len_utf8() }
        };
    }
    if !one.trim().is_empty() { out.push(one); }
    out.iter().map(|s| s.trim().to_owned()).collect()
}
fn is_rule(l: &str) -> bool { l.contains('|') && { let v = cells(l); !v.is_empty() && v.iter().all(|c| { let c = c.strip_prefix(':').unwrap_or(c); let c = c.strip_suffix(':').unwrap_or(c); !c.is_empty() && c.bytes().all(|b| b == b'-') }) } }
/// A table begins here, which it can right under a line of text too.
fn is_table(v: &[&str]) -> bool { v[0].contains('|') && v.get(1).is_some_and(|r| is_rule(r)) }

/// What's in a text. Lists and quotes hold others, though not for ever.
pub fn read(s: &str) -> Vec<Block> { blocks(&s.lines().collect::<Vec<_>>(), 0) }
const DEEP: u8 = 8;
/// Code that begins with this says how a file has changed. Its name comes after that, how many lines are new and gone, and where it is.
pub const PATCH: &str = "diff\u{1f}";
/// This is all of a file, and its lines have numbers. What it's written in comes after that.
pub const LINED: &str = "file\u{1f}";
fn blocks(v: &[&str], deep: u8) -> Vec<Block> {
    let (mut out, mut i) = (vec![], 0);
    while i < v.len() {
        let l = v[i];
        if l.trim().is_empty() { i += 1; continue; }
        if let Some((f, lang)) = fence(l) {
            let by = indent(l);
            let end = v[i + 1..].iter().position(|l| fence(l).is_some_and(|(g, r)| g.len() >= f.len() && g[..1] == f[..1] && r.is_empty())).map_or(v.len(), |n| i + 1 + n);
            out.push(Block::Code { lang: if lang.contains('\u{1f}') { lang.into() } else { lang.split([' ', ',', '{']).next().unwrap_or_default().into() }, text: v[i + 1..end].iter().map(|l| cut(l, by)).collect::<Vec<_>>().join("\n"), done: end < v.len() });
            i = end + 1;
            continue;
        }
        if let Some((text, n, done)) = math(&v[i..]) { out.push(Block::Math { text, done }); i += n; continue; }
        if deep < DEEP && let Some((t, inner, n)) = fold(&v[i..]) { out.push(Block::Fold(words(&t), blocks(&inner.iter().map(|l| &**l).collect::<Vec<_>>(), deep + 1))); i += n; continue; }
        if l.trim() == "</details>" { i += 1; continue; }
        if l.trim_start().starts_with("<!--") { i += v[i..].iter().position(|l| l.contains("-->")).map_or(v.len() - i, |n| n + 1); continue; }
        if let Some((name, t)) = foot(l) {
            let n = v[i + 1..].iter().take_while(|l| indent(l) >= 2 && !l.trim().is_empty()).count();
            let t = std::iter::once(t).chain(v[i + 1..=i + n].iter().map(|l| l.trim())).collect::<Vec<_>>().join("\n");
            out.push(Block::Foot(name.into(), words(&t)));
            i += n + 1;
            continue;
        }
        if let Some((n, t)) = title(l) { out.push(Block::Title(n, words(t))); i += 1; continue; }
        if is_line(l) { out.push(Block::Line); i += 1; continue; }
        if l.trim_start().starts_with('>') && deep < DEEP {
            let n = v[i..].iter().take_while(|l| l.trim_start().starts_with('>')).count();
            let inner: Vec<&str> = v[i..i + n].iter().map(|l| { let t = &l.trim_start()[1..]; t.strip_prefix(' ').unwrap_or(t) }).collect();
            let call = inner[0].trim().strip_prefix("[!").and_then(|s| s.split_once(']')).and_then(|(k, t)| Some((Call::read(k)?, t.trim_start_matches(['+', '-']).trim())));
            out.push(if let Some((k, t)) = call { Block::Call(k, words(t), blocks(&inner[1..], deep + 1)) } else { Block::Quote(blocks(&inner, deep + 1)) });
            i += n;
            continue;
        }
        if is_table(&v[i..]) {
            let end: Vec<bool> = cells(v[i + 1]).iter().map(|c| c.ends_with(':') && !c.starts_with(':')).collect();
            let n = v[i + 2..].iter().take_while(|l| l.contains('|') && (l.trim_start().starts_with('|') || item(l).is_none() && title(l).is_none() && fence(l).is_none() && !l.trim_start().starts_with('>'))).count();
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
                    let on = if empty { v[i + 1..].iter().find(|l| !l.trim().is_empty()).is_some_and(|l| indent(l) >= by.min(base + 2)) } else if indent(l) >= by.min(base + 2) { true } else { !v[i - 1].trim().is_empty() && item(l).is_none() && title(l).is_none() && fence(l).is_none() && !l.trim_start().starts_with('>') && !is_line(l) && !is_table(&v[i..]) };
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
        while let Some(l) = v.get(i + n) { if l.trim().is_empty() || fence(l).is_some() || title(l).is_some() || is_line(l) || l.trim_start().starts_with('>') && deep < DEEP || item(l).is_some() && deep < DEEP || math(&v[i + n..]).is_some() || foot(l).is_some() || is_table(&v[i + n..]) || l.trim_start().starts_with("<details") || l.trim() == "</details>" { break; } n += 1; }
        // People who write Chinese and English alike break lines where they want them.
        let t = v[i..i + n].iter().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
        out.push(pics(&t).map_or_else(|| Block::Text(words(&t)), Block::Pics));
        i += n;
    }
    out
}

/// A formula that has its lines to itself, how many those are, and whether its end is there.
fn math(v: &[&str]) -> Option<(String, usize, bool)> {
    let t = v[0].trim();
    for (a, z) in [("$$", "$$"), ("\\[", "\\]")] {
        let Some(r) = t.strip_prefix(a) else { continue };
        if let Some(n) = r.find(z) { return r[n + z.len()..].trim().is_empty().then(|| (r[..n].trim().to_owned(), 1, true)).filter(|r| !r.0.is_empty()); }
        let mut all = vec![r];
        for (i, l) in v[1..].iter().enumerate() {
            if let Some(n) = l.find(z) { if !l[n + z.len()..].trim().is_empty() { return None; } all.push(&l[..n]); return Some((all.join("\n").trim().into(), i + 2, true)); }
            // It would have ended by now.
            if i > 200 || fence(l).is_some() { return None; }
            all.push(l);
        }
        return Some((all.join("\n").trim().into(), v.len(), false));
    }
    // An environment stands for itself.
    let name = t.strip_prefix("\\begin{")?.split_once('}')?.0;
    if !["equation", "align", "gather", "aligned", "cases", "matrix", "pmatrix", "bmatrix", "array", "split", "multline"].contains(&name.trim_end_matches('*')) { return None; }
    let end = format!("\\end{{{name}}}");
    let n = v.iter().take(200).position(|l| l.trim().ends_with(&end));
    let to = n.map_or(v.len(), |n| n + 1);
    Some((v[..to].join("\n").trim().into(), to, n.is_some()))
}
/// What's in `<details>`: its title, the lines, and how many it takes.
fn fold(v: &[&str]) -> Option<(String, Vec<String>, usize)> {
    let first = v[0].trim_start().strip_prefix("<details")?;
    let first = &first[first.find('>')? + 1..];
    let (mut deep, mut n, mut all) = (1, 1, String::from(first));
    for l in &v[1..] {
        n += 1;
        deep += l.matches("<details").count() as i32 - l.matches("</details>").count() as i32;
        all.push('\n');
        if deep <= 0 { all += l.split("</details>").next().unwrap_or_default(); break; }
        all += l;
    }
    if n == 1 { all = all.replace("</details>", ""); }
    let (t, rest) = match (all.find("<summary>"), all.find("</summary>")) { (Some(a), Some(z)) if a < z => (all[a + 9..z].trim().to_owned(), format!("{}{}", &all[..a], &all[z + 10..])), (Some(a), _) => (all[a + 9..].trim().to_owned(), String::new()), _ => (String::new(), all) };
    Some((if t.is_empty() { tr("详情").into() } else { t }, rest.lines().map(Into::into).collect(), n))
}
fn foot(l: &str) -> Option<(&str, &str)> { let (n, t) = l.trim_start().strip_prefix("[^")?.split_once("]:")?; (!n.is_empty() && n.len() < 40 && !n.contains([' ', ']', '['])).then(|| (n, t.trim())) }
/// A number, or a name, as it stands above the line.
fn above(s: &str) -> String { if s.bytes().all(|b| b.is_ascii_digit()) { s.bytes().map(|b| ['⁰', '¹', '²', '³', '⁴', '⁵', '⁶', '⁷', '⁸', '⁹'][(b - b'0') as usize]).collect() } else { format!("[{s}]") } }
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
            b'\\' | b'$' if !m.code && let Some((t, n)) = formula(s, i, &mut open) => { flush!(); w.push(t, Mark { math: true, ..m }); i += n; from = i; continue; }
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
            b'[' if rest.starts_with("[^") && let Some(n) = rest.bytes().take(42).position(|b| b == b']').filter(|n| *n > 2 && !rest[..*n].contains(' ') && !rest[*n..].starts_with("](")) => { flush!(); w.push(&above(&rest[2..n]), m); i += n + 1; from = i; continue; }
            b'[' if m.link == 0 && deep < DEEP && closes > i => if let Some((name, to, n)) = link(rest) {
                flush!();
                w.links.push(to.into());
                inline(if name.is_empty() { to } else { name }, Mark { link: w.links.len().min(u16::MAX as usize) as u16, ..m }, w, deep + 1);
                i += n;
                from = i;
                continue;
            },
            b'<' if deep < DEEP && let Some((n, o)) = tag(rest, &mut open) => {
                flush!();
                if let Some((inner, name)) = o { inline(inner, match name { "kbd" | "code" => Mark { code: true, ..m }, "b" | "strong" | "mark" => Mark { bold: true, ..m }, "s" | "del" => Mark { gone: true, ..m }, _ => m }, w, deep + 1); }
                i += n;
                from = i;
                continue;
            }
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
/// A formula within a line that begins at this byte, and how long it is with its signs. What only looks like one, as amounts of money do, isn't.
fn formula<'a>(s: &'a str, i: usize, open: &mut Vec<(u8, usize)>) -> Option<(&'a str, usize)> {
    let r = &s[i..];
    if let Some(t) = r.strip_prefix("\\(") { if open.contains(&(b'(', 1)) { return None; } let Some(n) = t.find("\\)") else { open.push((b'(', 1)); return None }; return Some((t[..n].trim(), n + 4)).filter(|t| !t.0.is_empty()); }
    if !r.starts_with('$') || open.contains(&(b'$', 1)) { return None; }
    let k = if r.starts_with("$$") { 2 } else { 1 };
    let t = &r[k..];
    if k == 1 && t.starts_with(|c: char| c.is_whitespace()) { return None; }
    let mut at = 0;
    loop {
        let Some(n) = t[at..].find('$') else { open.push((b'$', 1)); return None };
        let n = at + n;
        if t[..n].ends_with('\\') { at = n + 1; continue; }
        if k == 2 { return (t[n..].starts_with("$$") && n > 0).then(|| (t[..n].trim(), n + 4)); }
        let ends = !t[..n].ends_with(|c: char| c.is_whitespace()) && !t[n + 1..].starts_with(|c: char| c.is_ascii_digit());
        // Only formulas have so little Chinese in them: `$5 和 $6` is none.
        return (n > 0 && ends && !t[..n].contains("\n\n") && !t[..n].contains('`') && (t[..n].is_ascii() || t[..n].contains('\\'))).then(|| (&t[..n], n + 2));
    }
}
/// A tag of HTML that says something about what's in it: how long all of it is, with what's in it and its name. One that's by itself is only left out.
fn tag<'a>(s: &'a str, open: &mut Vec<(u8, usize)>) -> Option<(usize, Option<(&'a str, &'a str)>)> {
    const KNOWN: [&str; 18] = ["kbd", "code", "b", "strong", "mark", "s", "del", "i", "em", "u", "ins", "sub", "sup", "span", "small", "p", "div", "center"];
    let r = s[1..].strip_prefix('/').unwrap_or(&s[1..]);
    let name = &r[..r.find(|c: char| !c.is_ascii_alphanumeric())?];
    let which = KNOWN.iter().position(|k| *k == name)?;
    let end = s.bytes().take(300).position(|b| b == b'>')? + 1;
    if s.starts_with("</") { return Some((end, None)); }
    let close = format!("</{name}>");
    let n = if open.contains(&(b'<', which)) { None } else { s[end..].find(&close) };
    if n.is_none() { open.push((b'<', which)); }
    Some(n.map_or((end, None), |n| (end + n + close.len(), Some((&s[end..end + n], name)))))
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
    if (matches!(l.as_str(), "diff" | "patch") || l.starts_with(PATCH)) { let mut at = 0; for p in s.split_inclusive('\n') { put(at..at + p.len(), if p.starts_with('+') { Tint::Text } else if p.starts_with('-') { Tint::Number } else if p.starts_with("@@") { Tint::Word } else { Tint::Plain }); at += p.len(); } return out; }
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
    fn plain(w: &Words) -> String { w.marks.iter().map(|(r, m)| { let t = &w.text[r.clone()]; let t = if m.code { format!("`{t}`") } else if m.math { format!("${t}$") } else { t.into() }; let t = if m.bold { format!("<b>{t}</b>") } else { t }; let t = if m.gone { format!("<s>{t}</s>") } else { t }; if m.link > 0 { format!("<{}|{t}>", w.links[m.link as usize - 1]) } else { t } }).collect() }
    fn show(v: &[Block]) -> String {
        v.iter().map(|b| match b {
            Block::Title(n, w) => format!("h{n} {}", plain(w)), Block::Text(w) => plain(w).replace('\n', "/"), Block::Code { lang, text, done } => format!("code {lang}: {}{}", text.replace('\n', "/"), if *done { "" } else { "…" }), Block::Math { text, done } => format!("math {}{}", text.replace('\n', "/"), if *done { "" } else { "…" }), Block::Call(k, t, b) => format!("{k:?} {}: {}", plain(t), show(b)), Block::Fold(t, b) => format!("fold {}: {}", plain(t), show(b)), Block::Foot(n, t) => format!("foot {n}: {}", plain(t)), Block::Line => "---".into(),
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
    fn formulas() {
        is("能量 $E = mc^2$，还有 \\(a_1\\)。", "能量 $E = mc^2$，还有 $a_1$。");
        // Money isn't one, and one that isn't closed stays as it is.
        is("要 $5 和 $6", "要 $5 和 $6");
        is("$5 to $10", "$5 to $10");
        is("写到 $x^", "写到 $x^");
        is("`$a$` \\$b$", "`$a$` $b$");
        is("**粗 $x$**", "<b>粗 </b><b>$x$</b>");
        is("前\n$$\n\\frac{a}{b}\n$$\n后", "前 | math \\frac{a}{b} | 后");
        is("$$ x $$", "math x");
        is("$$\nx +", "math x +…");
        is("\\[\na\n\\]", "math a");
        is("\\begin{cases}\na\n\\end{cases}", "math \\begin{cases}/a/\\end{cases}");
        is("- 一\n\n  $$x$$", "[- 一 | math x]");
    }
    #[test]
    fn what_else_there_is() {
        is("> [!NOTE]\n> 一", "Note : 一");
        is("> [!warning] 小心\n> - 一", "Warning 小心: [- 一]");
        is("> [!哪种]\n> 一", "> [!哪种]/一");
        is("<details>\n<summary>更多 `a`</summary>\n\n- 一\n\n</details>\n后", "fold 更多 `a`: [- 一] | 后");
        is("<details><summary>还没", "fold 还没: ");
        is("说法[^1]和[^a]\n\n[^1]: 出处 *x*\n  接着\n[^a]: 二", "说法¹和[a] | foot 1: 出处 <b>x</b>\n接着 | foot a: 二");
        is("按 <kbd>Ctrl</kbd>，H<sub>2</sub>O，a < b > c <unknown>", "按 `Ctrl`，H2O，a < b > c <unknown>");
        is("<!-- 看不见\n的 -->\n一", "一");
    }
    #[test]
    fn long_texts_take_no_time() {
        // Only what this thread itself takes: others may keep the machine busy.
        let now = || { let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 }; unsafe { libc::clock_gettime(libc::CLOCK_THREAD_CPUTIME_ID, &mut t) }; t.tv_sec as f64 + t.tv_nsec as f64 / 1e9 };
        let from = now();
        for (s, n) in [("**a ", 60_000), ("[a ", 60_000), ("`a``b ", 60_000), ("*a _b ", 60_000), ("a|b\n", 60_000), ("$a ", 60_000), ("$$\n", 60_000), ("\\(a ", 60_000), ("<b>", 60_000), ("<details>\n", 60_000), ("[^", 60_000)] { read(&s.repeat(n / s.len())); }
        let took = now() - from;
        assert!(took < 3.0, "{took}");
        assert_eq!(read("## 学习 C#\n\n# 一 ##"), [Block::Title(2, words("学习 C#")), Block::Title(1, words("一"))]);
    }
    #[test]
    fn blocks_are_told_apart() {
        is("## 顺序\n\n第一段\n接着\n\n---\n\n第二段", "h2 顺序 | 第一段/接着 | --- | 第二段");
        is("说明：\n```rust ignore\nfn a() {}\n\n  b\n```\n后面", "说明： | code rust: fn a() {}//  b | 后面");
        is("```\n还没写完\nx", "code : 还没写完/x…");
        is("> 一\n> 二\n三", "> 一/二 | 三");
        is("| a | b |\n|---|--:|\n| `x|y` | 2 |\n| 3 \\| 4 |\n完", "table a,b / `x|y`,2 / 3 | 4 [false, true] | 完");
        is("", "");
        is("#不是标题\n# ", "#不是标题 | h1 ");
    }
    #[test]
    fn a_table_can_be_right_under_a_text() {
        is("**删掉**\n| 项 | 说明 |\n|----|------|\n| `nest/`（4 文件） | 残留 |\n| `jk/{p1,p2}.jpg` | 图；不欠 commit |\n\n**留下**", "<b>删掉</b> | table 项,说明 / `nest/`（4 文件）,残留 / `jk/{p1,p2}.jpg`,图；不欠 commit [false, false] | <b>留下</b>");
        is("一\n二\na | b\n--- | :-:\n1 | 2\n后面", "一/二 | table a,b / 1,2 [false, false] | 后面");
        is("- 项：\n  | a | b |\n  |---|---|\n  | 1 | 2 |\n- 下一项", "[- 项： | table a,b / 1,2 [false, false]; - 下一项]");
        is("- 项：\n| a | b |\n|---|---|\n| 1 | 2 |", "[- 项：] | table a,b / 1,2 [false, false]");
        is("> 说明\n> | a | b |\n> |---|---|\n> | 1 | 2 |\n>\n> 完", "> 说明 | table a,b / 1,2 [false, false] | 完");
        is("| a | b |\n|---|---|\n| 1 | 2 |\n- x | y\n# 三 | 四", "table a,b / 1,2 [false, false] | [- x | y] | h1 三 | 四");
        // What's in a cell: signs that stand for themselves, code with lines in it, code without an end.
        is("| a | b |\n|---|---|\n| C:\\dir\\ | `a \\| b` |\n| ``x`|y`` | 一个 ` 而已 |\n| \\` | | \n| 只有一格 |", "table a,b / C:\\dir\\,`a | b` / `x`|y`,一个 ` 而已 / `, / 只有一格 [false, false]");
        // Neither of these is one.
        is("a | b\n接着", "a | b/接着");
        is("a | b\n| - x |", "a | b/| - x |");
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
            fn check(v: &[Block]) { for b in v { match b { Block::Text(w) | Block::Title(_, w) => { let mut at = 0; for (r, _) in &w.marks { assert_eq!(r.start, at); at = r.end; } assert_eq!(at, w.text.len()); } Block::List(l) => l.iter().for_each(|i| check(&i.1)), Block::Quote(q) | Block::Call(_, _, q) | Block::Fold(_, q) => check(q), Block::Code { lang, text, .. } => { let mut at = 0; for (r, _) in tint(lang, text) { assert_eq!(r.start, at); at = r.end; } assert_eq!(at, text.len()); } _ => {} } } }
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
