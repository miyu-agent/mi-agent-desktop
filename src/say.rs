//! How mi itself writes things in the language of the window: numbers, how long something took, the steps in one line, and what stands above the field while
//! it works. The same words in the same form as in the terminal, from its `meter.rs`, `status.rs`, `timeline.rs` and `tx`.

use std::time::Duration;

use crate::talk::{Kind, State, Step};
use crate::words::{tr, zh};

/// To the nearest, and to the even one in the middle.
fn even(n: u64, by: u64) -> u64 { let (q, r) = (n / by, n % by); q + (r * 2 > by || r * 2 == by && q % 2 == 1) as u64 }
pub fn tenths(t: u64) -> String { if t.is_multiple_of(10) { (t / 10).to_string() } else { format!("{}.{}", t / 10, t % 10) } }
/// `950`, `12.3k`, `1.4M`, `1B`.
pub fn count(n: u64) -> String {
    if n < 1000 { return n.to_string(); }
    let mut unit = 1000;
    for mark in ["k", "M", "B"] { let t = even(n * 10, unit); if t < 10_000 || mark == "B" { return tenths(t) + mark; } unit *= 1000; }
    unreachable!()
}
/// `12s`, `1m 05s`, `1h 02m 05s`.
pub fn clock(s: u64) -> String { if s >= 3600 { format!("{}h {:02}m {:02}s", s / 3600, s / 60 % 60, s % 60) } else if s >= 60 { format!("{}m {:02}s", s / 60, s % 60) } else { format!("{s}s") } }
/// `16.9s`, and from a minute on `1m 05s`.
pub fn took(s: f32) -> String { let t = even((s.max(0.0) as f64 * 1000.0).round() as u64, 100); if t >= 600 { clock(t / 10) } else { format!("{}.{}s", t / 10, t % 10) } }
/// About how many tokens a thought was. mi goes by how long it is in the way it's sent, where some letters are two.
pub fn tokens(text: &str) -> String { if text.is_empty() { String::new() } else { count(((text.len() + text.bytes().filter(|b| matches!(b, b'\n' | b'\t' | b'"' | b'\\')).count()) as u64 / 3).max(1)) } }
/// So much of it, with one more digit where that isn't a whole one: `54.7%`.
pub fn part(n: u64, of: u64) -> String { tenths(even(n * 1000, of.max(1))) + "%" }
/// The tenths of a percent that each of these is of `of`, so that they add up to what `all` of them is said to be.
pub fn shares(v: &[u64], all: u64, of: u64) -> Vec<u64> {
    let of = of.max(1);
    let mut out: Vec<u64> = v.iter().map(|n| n * 1000 / of).collect();
    let mut order: Vec<usize> = (0..v.len()).collect();
    order.sort_by_key(|i| std::cmp::Reverse(v[*i] * 1000 % of));
    let left = even(all * 1000, of).saturating_sub(out.iter().sum());
    for i in order.into_iter().take(left as usize) { out[i] += 1; }
    out
}

/// What there is in the context: `4.1k/128k(3.2%)`.
pub fn context(used: u64, size: u64) -> String { if size > 0 { format!("{}/{}({})", count(used), count(size), part(used, size)) } else { count(used) } }

/// What the user has set for a session, and what it would be without that.
pub fn window(set: Option<u64>, usual: Option<u64>) -> Option<String> { let n = count(set?); Some(match usual { Some(u) => tr!("{}（本会话设置，默认 {}）", n, count(u)), None => tr!("{}（本会话设置）", n) }) }
/// The model's service has told that less fits than was set.
pub fn smaller(set: Option<u64>, size: u64) -> Option<String> { (size > 0 && set.is_some_and(|n| size < n)).then(|| tr!("模型服务的实际窗口较小，为 {}", count(size))) }
/// The same as mi's `应为 0，或者 8000 到 100000000 的整数`, with the numbers as they're written elsewhere.
pub fn range(s: &str) -> Option<String> {
    let n: Vec<u64> = s.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map_while(|s| s.parse().ok()).collect();
    if let [0, least, most] = n[..] { Some(tr!("上下文窗口应为 0，或者 {} 到 {}", count(least), count(most))) } else { None }
}
/// How many tokens somebody has written, as mi's terminal reads it: `200000`, `200k`, `1.5m`. 0 for `default`.
pub fn meant(s: &str) -> Option<u64> {
    if s.eq_ignore_ascii_case("default") { return Some(0); }
    let (n, unit) = match s.as_bytes().last()? { b'k' | b'K' => (&s[..s.len() - 1], 1000), b'm' | b'M' => (&s[..s.len() - 1], 1_000_000), _ => (s, 1) };
    let (whole, part) = n.split_once('.').unwrap_or((n, "0"));
    let all = |s: &str| (1..=12).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit());
    if !all(whole) || !all(part) || unit == 1 && n.len() > whole.len() { return None; }
    // That's what takes a setting back, which is written in another way here.
    Some(whole.parse::<u64>().ok()? * unit + part.parse::<u64>().ok()? * unit / 10u64.pow(part.len() as u32)).filter(|n| *n > 0)
}

/// Between the parts of a line.
pub const SEP: &str = " · ";

/// The steps in one line, `Ran 2 commands · 1 thought · 3s`, and which parts of it tell of errors. `span` is how long all of it took.
pub fn steps(v: &[Step], span: f32) -> Vec<(String, bool)> {
    let n = |f: &dyn Fn(&Step) -> bool| v.iter().filter(|s| f(s)).count();
    let (cmds, thoughts, bad) = (n(&|s| s.kind == Kind::Command), n(&|s| s.kind == Kind::Think), n(&|s| s.state == State::Failed));
    let tools = v.len() - cmds - thoughts;
    let long = clock((span.round() as u64).max(1));
    if cmds + tools == 0 { return vec![(tr!("思考了 {}", long), false)]; }
    let mut out = vec![];
    // A single command goes by what it was for.
    let all = cmds == 1 && tools == 0 && bad > 0;
    if let Some(s) = v.iter().find(|s| s.kind == Kind::Command && s.told).filter(|_| cmds == 1) { out.push((s.title.clone(), all)); }
    else if cmds > 0 { out.push((tr!("执行了 {} 条命令", cmds), all)); }
    else { out.push((tr!("使用了 {} 个工具", tools), false)); }
    if cmds > 0 && tools > 0 { out.push((tr!("{} 个工具", tools), false)); }
    if thoughts > 0 { out.push((tr!("{} 次思考", thoughts), all)); }
    if bad > 0 { out.push((tr!("{} 个错误", bad), true)); }
    out.push((long, all));
    out
}

/// The sign of a step, as in the terminal: from Nerd Fonts, and what it uses for other fonts.
pub fn sign(kind: Kind, bad: bool) -> [char; 2] {
    if bad { ['\u{f00d}', '✗'] } else { match kind { Kind::Command => ['\u{f489}', '$'], Kind::View => ['\u{f0f6}', '⚙'], Kind::Think => ['\u{f0768}', '✳'], Kind::Wait => ['\u{f017}', '◷'], Kind::Agent | Kind::Other => ['\u{f0ad}', '⚙'] } }
}
/// How something in the background ended, from the line that mi has for it. None when it was only stopped, or is something else.
pub fn ended(line: &str) -> Option<bool> {
    let is = |v: [&str; 4]| v.iter().any(|s| line.starts_with(s));
    if is(["后台命令完成", "子代理完成", "Background command done", "Subagent done"]) { Some(true) } else if is(["后台命令失败", "子代理出错", "Background command failed", "Subagent stopped on an error"]) { Some(false) } else { None }
}
/// The sign of what came to pass in the background, and of a packed context.
pub const DONE: [char; 2] = ['●'; 2];

const FIRST: [&str; 7] = [zh!("深度求索"), zh!("思考中"), zh!("斟酌中"), zh!("琢磨中"), zh!("推敲中"), zh!("容我想想"), zh!("稍等片刻")];
const LATER: [&str; 4] = [zh!("抽丝剥茧"), zh!("穿针引线"), zh!("仔细推敲"), zh!("细细琢磨")];
const LAST: [&str; 3] = [zh!("深思熟虑"), zh!("反复推敲"), zh!("还在琢磨")];
/// A word stays for this long.
const DWELL: u64 = 16;
/// How long the light takes from one side to the other.
pub const SWEEP: Duration = Duration::from_millis(3000);
/// What stands above the field: a word that has nothing to do with what's going on, up to three dots, and for how long already.
/// `seed` makes it another one in another turn.
pub fn pulse(d: Duration, seed: u32) -> String {
    let s = d.as_secs();
    let pick = |s: u64| -> &'static str {
        let v: &[&'static str] = if s >= 90 { &LAST } else if s >= 30 { &LATER } else { &FIRST };
        // Never the same one twice in a row.
        v[(s / DWELL * (1 + seed as u64 % (v.len() as u64 - 1)) + seed as u64 / 7) as usize % v.len()]
    };
    let shown = 1 + (d.as_millis() % SWEEP.as_millis() * 3 / SWEEP.as_millis()) as usize;
    format!("{}{:<3} {}", tr(pick(s)), &"..."[..shown], clock(s))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tokens_are_read_as_in_the_terminal() {
        for (s, n) in [("200000", 200_000), ("200k", 200_000), ("12.5K", 12_500), ("1.5m", 1_500_000), ("1M", 1_000_000), ("0200000", 200_000), ("1.0005k", 1000), ("Default", 0)] { assert_eq!(meant(s), Some(n), "{s}"); }
        for s in ["", "0", "0k", "-1", "k", ".5m", "1.m", "1.5", "200 k", "200kb", "二十万😀", "99999999999999999999", "off", "１００k", "1e6", "+9000"] { assert_eq!(meant(s), None, "{s}"); }
    }
    use crate::words::{Tongue, set};
    fn step(kind: Kind, state: State) -> Step { Step { id: String::new(), kind, title: "看看".into(), told: false, about: String::new(), command: String::new(), text: String::new(), pics: vec![], state, since: None, took: Some(1.0), open: false, job: String::new(), back: false } }
    fn line(v: &[Step], s: f32, zh: bool) -> String { set(if zh { Tongue::Zh } else { Tongue::En }); steps(v, s).into_iter().map(|p| p.0).collect::<Vec<_>>().join(SEP) }

    #[test]
    fn shares_add_up() {
        let v = [32_900, 20_000, 12_200, 10_200, 8_700, 3_900, 1_300, 829, 765, 206];
        let of = shares(&v, 91_000, 128_000);
        assert_eq!((of.iter().sum::<u64>(), part(91_000, 128_000)), (711, "71.1%".into()));
        assert_eq!((of[0], of[9], tenths(of[1])), (257, 2, "15.6".into()));
        assert_eq!((shares(&[], 0, 0), shares(&[1, 1, 1], 3, 3)), (vec![], vec![334, 333, 333]));
    }
    #[test]
    fn numbers_are_as_in_the_terminal() {
        assert_eq!([0, 950, 1000, 1230, 12_345, 99_949, 128_000, 999_950, 1_400_000].map(count), ["0", "950", "1k", "1.2k", "12.3k", "99.9k", "128k", "1M", "1.4M"]);
        assert_eq!([5, 65, 3725].map(clock), ["5s", "1m 05s", "1h 02m 05s"]);
        assert_eq!([0.04, 0.458, 16.94, 59.96, 65.2].map(took), ["0.0s", "0.5s", "16.9s", "1m 00s", "1m 05s"]);
        assert_eq!((part(770, 1000), part(997, 1000), tokens(""), tokens("想"), tokens(&"a".repeat(3690))), ("77%".into(), "99.7%".into(), String::new(), "1".into(), "1.2k".into()));
    }
    #[test]
    fn steps_in_one_line() {
        use Kind::*;
        let of = |v: &[Kind]| v.iter().map(|k| step(*k, State::Done)).collect::<Vec<_>>();
        assert_eq!(line(&of(&[Command, Think, Command]), 65.0, false), "Ran 2 commands · 1 thought · 1m 05s");
        assert_eq!(line(&of(&[Command, Think, Command]), 65.0, true), "执行了 2 条命令 · 1 次思考 · 1m 05s");
        assert_eq!((line(&of(&[Think]), 0.2, false), line(&of(&[Think]), 3.4, true)), ("Thought for 1s".into(), "思考了 3s".into()));
        assert_eq!(line(&of(&[View]), 2.0, false), "Used 1 tool · 2s");
        let mut v = of(&[Command, View, Think, Think]);
        v[1].state = State::Failed;
        assert_eq!(line(&v, 9.0, false), "Ran 1 command · 1 tool · 2 thoughts · 1 err · 9s");
        v[0].told = true;
        assert_eq!(line(&v, 9.0, false), "看看 · 1 tool · 2 thoughts · 1 err · 9s");
        assert_eq!(steps(&v, 9.0).iter().filter(|p| p.1).count(), 1);
    }
    #[test]
    fn a_word_gives_way_to_another() {
        for seed in 0..40 { let w = |s: u64| pulse(Duration::from_secs(s), seed).split('.').next().unwrap().to_owned(); assert_ne!(w(0), w(16)); assert_ne!(w(33), w(49)); assert_ne!(w(97), w(113)); }
        assert!(pulse(Duration::from_millis(1100), 1).ends_with("..  1s") && pulse(Duration::from_secs(65), 1).ends_with("1m 05s"));
    }
    #[test]
    fn signs_and_the_context() {
        assert_eq!([sign(Kind::Command, false)[0], sign(Kind::Think, false)[1], sign(Kind::View, true)[0]], ['\u{f489}', '✳', '\u{f00d}']);
        assert_eq!([ended("后台命令完成 · 找出测试失败的原因 · 3s"), ended("后台命令失败 · 编译"), ended("测试失败了两个，修改完成")], [Some(true), Some(false), None]);
        assert_eq!([context(4100, 128000), context(5100, 1_000_000), context(7, 0)], ["4.1k/128k(3.2%)", "5.1k/1M(0.5%)", "7"]);
    }
}
