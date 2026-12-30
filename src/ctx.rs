//! What's in the context of a session: its parts in the order they're sent, about how much each of them takes, and the text of each.
//! LiteMiyu tells the whole request if it can. If it can't, what's known of the conversation is counted, and the rest is said to be the rest.

use qingqi::el::{self, Color, Cut, col, row, text};
use qingqi::scroll::Scroll;
use serde_json::Value;

use crate::app::{App, Do, Shape};
use crate::bend::mark;
use crate::look::a;
use crate::say::{SEP, context, count, part};
use crate::signs::Sign;
use crate::talk::{From, Kind, Part, Tell, Turn};
use crate::view::El;
use crate::words::{begun, tr, tr_as, zh};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sort { Prompt, Tools, Past, User, Say, Think, Run, View, Tool, Note, Picture, /** What nobody has told us. */ Rest }
const SORTS: [Sort; 12] = [Sort::Prompt, Sort::Tools, Sort::Past, Sort::User, Sort::Say, Sort::Think, Sort::Run, Sort::View, Sort::Tool, Sort::Note, Sort::Picture, Sort::Rest];
impl Sort {
    pub fn name(self) -> &'static str { tr_as(match self { Sort::Prompt => zh!("提示词"), Sort::Tools => zh!("工具的说明"), Sort::Past => zh!("压缩以后的历史"), Sort::User => zh!("你的消息"), Sort::Say => zh!("回答"), Sort::Think => zh!("思考"), Sort::Run => zh!("执行命令"), Sort::View => zh!("查看"), Sort::Tool => zh!("其他工具"), Sort::Note => zh!("自动附带的信息"), Sort::Picture => zh!("图片"), Sort::Rest => zh!("提示词、工具的说明等") }, "kind") }
    /// Far enough from each other, on a dark ground and on a light one.
    fn colour(self, dark: bool) -> Color {
        let (d, l) = match self {
            Sort::Prompt => (0x9aa5b8, 0x64748b), Sort::Tools => (0x6b7a90, 0x94a3b8), Sort::Past => (0xb98a63, 0x92613a), Sort::User => (0x62aef5, 0x2f7fd1), Sort::Say => (0x5bc894, 0x1f9d63), Sort::Think => (0xb896f2, 0x8457d6),
            Sort::Run => (0xefa75a, 0xd07a1c), Sort::View => (0x4cc3cc, 0x12909b), Sort::Tool => (0xe5819f, 0xcc4a70), Sort::Note => (0xcdbb62, 0xa08a1e), Sort::Picture => (0xd886d4, 0xb347ae), Sort::Rest => (0x7d8896, 0x8b95a3),
        };
        let c = if dark { d } else { l };
        [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
    }
}
/// One thing in it: what it is, its text, and what came of it, if it's a call.
#[derive(Clone, Debug, PartialEq)]
pub struct Bit { pub sort: Sort, pub name: String, pub text: String, pub out: Option<String>, pub tokens: u64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Context { pub of: String, /** That's all of it, just as it would be sent. */ pub whole: bool, pub bits: Vec<Bit>, pub all: u64 }
/// The window with the text of each.
#[derive(Default)]
pub struct Raw { pub at: usize, pub filter: u8, pub list: Scroll, pub v: Vec<Turn> }

fn s(v: &Value) -> &str { v.as_str().unwrap_or_default() }
/// The beginning of a text, for a list.
fn line(t: &str) -> String { t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(80).collect() }
/// About how many tokens it is.
fn weigh(t: &str) -> f64 { let ascii = t.bytes().filter(u8::is_ascii).count(); ascii as f64 / 3.9 + (t.chars().count() - ascii) as f64 * 0.75 }
fn pretty(v: &Value) -> String { serde_json::to_string_pretty(v).unwrap_or_default() }
impl Bit {
    fn new(sort: Sort, name: impl Into<String>, text: impl Into<String>) -> Self { Bit { sort, name: name.into(), text: text.into(), out: None, tokens: 0 } }
    fn weight(&self) -> f64 { if self.sort == Sort::Picture { 1000.0 } else { weigh(&self.text) + self.out.as_ref().map_or(0.0, |o| weigh(o)) + 6.0 } }
    pub fn page(&self) -> String {
        let block = |t: &str| crate::leaf::fenced(t, "", false);
        match &self.out { Some(o) => tr!("**参数**\n\n{}\n**结果**\n\n{}", block(&self.text), block(o)), None => block(&self.text) }
    }
    fn part(&self) -> u8 { match self.sort { Sort::Prompt => 1, Sort::Tools => 2, _ => 3 } }
}
/// What LiteMiyu puts around things that it tells the model, and what each of them is.
const TAGS: &[(&str, &str)] = &[("env", zh!("环境")), ("user", zh!("个人资料")), ("command-ended", zh!("后台命令结束")), ("scheduled-task", zh!("定时触发")), ("loop-wakeup", zh!("定时触发")), ("turn-ended", zh!("上一轮的结果")), ("session-message", zh!("其他会话的消息")), ("user-shell", zh!("你执行的命令")), ("subagent-report", zh!("子代理的报告")), ("subagent-message", zh!("子代理的消息")),
    ("skills-changed", zh!("技能的变化")), ("memory", zh!("记忆")), ("tool-guide", zh!("工具的用法")), ("image-description", zh!("图片的描述")), ("reply-cut", zh!("回答被中断")), ("reply-empty", zh!("回答是空的")), ("output-limit", zh!("达到输出上限")), ("log-damaged", zh!("记录损坏")), ("fork", zh!("分出来的对话")),
    ("active-command", zh!("正在运行的任务")), ("active-subagent", zh!("正在运行的任务")), ("active-jobs", zh!("正在运行的任务")), ("active-wakeup", zh!("正在运行的任务")), ("active-loop", zh!("正在运行的任务")), ("conversation-checkpoint", zh!("压缩以后的历史"))];
/// What the user has said, apart from what came along with it.
fn said(t: &str, out: &mut Vec<Bit>) {
    let (mut rest, mut own) = (t, String::new());
    while !rest.is_empty() {
        let tag = TAGS.iter().find(|(n, _)| rest.strip_prefix('<').and_then(|r| r.strip_prefix(n)).is_some_and(|r| r.starts_with([' ', '>', '/', '\n'])));
        let end = tag.and_then(|(n, _)| {
            let close = format!("</{n}>");
            let head = rest.find('>')? + 1;
            if rest[..head].ends_with("/>") { return Some(head); }
            rest.find(&close).map(|i| i + close.len())
        });
        if let (Some((n, name)), Some(end)) = (tag, end) {
            out.push(Bit::new(if *n == "conversation-checkpoint" { Sort::Past } else { Sort::Note }, tr(name), &rest[..end]));
            rest = rest[end..].trim_start_matches('\n');
        } else {
            let to = rest.find('\n').map_or(rest.len(), |i| i + 1);
            own += &rest[..to];
            rest = &rest[to..];
        }
    }
    let own = own.trim_matches('\n');
    if !own.trim().is_empty() { out.push(Bit::new(Sort::User, line(own), own)); }
}
/// A tool that's called, with what it's called with.
fn call(name: &str, args: &Value) -> Bit {
    let v = match args { Value::String(t) => serde_json::from_str(t).unwrap_or_else(|_| args.clone()), v => v.clone() };
    let of = |k: &str| s(&v[k]).to_owned();
    let (sort, title) = match name { "shell" => (Sort::Run, Some(of("description")).filter(|d| !d.is_empty()).unwrap_or_else(|| line(&of("command")))), "view" => (Sort::View, of("path")), "schedule_wakeup" => (Sort::Tool, tr("定时触发").into()), _ => (Sort::Tool, name.to_owned()) };
    Bit { out: Some(String::new()), ..Bit::new(sort, title, if name == "shell" && v["command"].is_string() { let mut o = v.clone(); let c = of("command"); if let Some(o) = o.as_object_mut() { o.remove("command"); } format!("{c}\n\n{}", pretty(&o)) } else { pretty(&v) }) }
}
/// What comes with a message: a text, or a list of texts and pictures.
fn pieces(v: &Value, mut each: impl FnMut(Result<&str, ()>)) {
    if let Some(t) = v.as_str() { return each(Ok(t)); }
    for p in v.as_array().into_iter().flatten() {
        match s(&p["type"]) { "text" | "input_text" | "output_text" => each(Ok(s(&p["text"]))), "image_url" | "input_image" | "image" | "input_file" | "document" | "file" => each(Err(())), _ => {} }
    }
}
fn from_user(v: &Value, out: &mut Vec<Bit>) {
    let (mut all, mut n) = (String::new(), 0);
    pieces(v, |p| match p { Ok(t) => all += t, Err(()) => n += 1 });
    // A picture is announced by its name.
    let mut names = vec![];
    while let Some(i) = all.find("<image name=\"") && let Some(j) = all[i..].find(">").map(|j| i + j + 1) {
        names.push(all[i + 13..j].split('"').next().unwrap_or_default().to_owned());
        all.replace_range(i..j, "");
    }
    let all = if names.is_empty() { all } else { all.replace("</image>", "") };
    said(&all, out);
    for i in 0..n { out.push(Bit::new(Sort::Picture, names.get(i).cloned().unwrap_or_else(|| tr("图片").into()), tr("图片的内容没有列出。"))); }
}
/// The result of a call goes to where it was called.
fn result(id: &str, v: &Value, ids: &[(String, usize)], out: &mut Vec<Bit>) {
    let (mut all, mut n) = (String::new(), 0);
    pieces(v, |p| match p { Ok(t) => all += t, Err(()) => n += 1 });
    match ids.iter().rev().find(|i| i.0 == id) { Some((_, i)) => { let o = out[*i].out.get_or_insert_default(); o.push_str(&all); } None => out.push(Bit::new(Sort::Tool, tr("结果"), all)) }
    for _ in 0..n { out.push(Bit::new(Sort::Picture, tr("图片"), tr("图片的内容没有列出。"))); }
}
/// All of it, from what LiteMiyu would send.
fn whole(v: &Value) -> Vec<Bit> {
    let (r, mut out, mut ids) = (&v["request"], vec![], vec![]);
    for t in r["tools"].as_array().into_iter().flatten() { let f = if t["function"].is_object() { &t["function"] } else { t }; out.push(Bit::new(Sort::Tools, s(&f["name"]), format!("{}\n\n{}", s(&f["description"]), pretty(if f["parameters"].is_null() { &f["input_schema"] } else { &f["parameters"] })))); }
    let prompt = |v: &Value, out: &mut Vec<Bit>| { let mut t = String::new(); pieces(v, |p| if let Ok(x) = p { t += x; }); if !t.is_empty() { out.insert(0, Bit::new(Sort::Prompt, line(&t), t)); } };
    let mut texts = vec![];
    if !r["system"].is_null() { texts.push(&r["system"]); }
    if !r["instructions"].is_null() { texts.push(&r["instructions"]); }
    let list = if r["messages"].is_array() { &r["messages"] } else { &r["input"] };
    for m in list.as_array().into_iter().flatten() { if s(&m["role"]) == "system" || s(&m["role"]) == "developer" { texts.push(&m["content"]); } }
    for t in texts.into_iter().rev() { prompt(t, &mut out); }
    let mut called = |id: &str, b: Bit, out: &mut Vec<Bit>| { ids.push((id.to_owned(), out.len())); out.push(b); };
    let mut results: Vec<(&str, &Value)> = vec![];
    // First everything that's called has its place, and then what came of it.
    for m in list.as_array().into_iter().flatten() {
        match (s(&m["role"]), s(&m["type"])) {
            ("system" | "developer", _) => {}
            ("tool", _) => results.push((s(&m["tool_call_id"]), &m["content"])),
            (_, "function_call") => called(s(&m["call_id"]), call(s(&m["name"]), &m["arguments"]), &mut out),
            (_, "function_call_output") => results.push((s(&m["call_id"]), &m["output"])),
            (_, "reasoning") => { let mut t = String::new(); for p in m["summary"].as_array().into_iter().chain(m["content"].as_array()).flatten() { t += s(&p["text"]); } if t.is_empty() { t = s(&m["encrypted_content"]).to_owned(); } out.push(Bit::new(Sort::Think, line(&t), t)); }
            ("assistant", _) => {
                let think = [s(&m["reasoning_content"]), s(&m["reasoning"])].concat();
                if !think.is_empty() { out.push(Bit::new(Sort::Think, line(&think), think)); }
                for p in m["content"].as_array().into_iter().flatten() {
                    match s(&p["type"]) { "thinking" | "redacted_thinking" => { let t = [s(&p["thinking"]), s(&p["data"])].concat(); out.push(Bit::new(Sort::Think, line(&t), t)); } "tool_use" => called(s(&p["id"]), call(s(&p["name"]), &p["input"]), &mut out), "text" | "output_text" => out.push(Bit::new(Sort::Say, line(s(&p["text"])), s(&p["text"]))), _ => {} }
                }
                if let Some(t) = m["content"].as_str().filter(|t| !t.is_empty()) { out.push(Bit::new(Sort::Say, line(t), t)); }
                for c in m["tool_calls"].as_array().into_iter().flatten() { called(s(&c["id"]), call(s(&c["function"]["name"]), &c["function"]["arguments"]), &mut out); }
            }
            _ => {
                if let Some(v) = m["content"].as_array() { for p in v { if s(&p["type"]) == "tool_result" { results.push((s(&p["tool_use_id"]), &p["content"])); } } }
                from_user(&m["content"], &mut out);
            }
        }
    }
    for (id, v) in results { result(id, v, &ids, &mut out); }
    out
}
/// What LiteMiyu tells the model at the beginning stands before the first words of the user, without anything around it. What those are is known from the conversation.
fn apart(v: Vec<Bit>, turns: &[Turn]) -> Vec<Bit> {
    let mut first = v.iter().any(|b| b.sort == Sort::User);
    let own: Vec<&str> = turns.iter().filter_map(|t| match &t.from { From::User { text, .. } => Some(text.trim()), _ => None }).filter(|t| !t.is_empty()).collect();
    let mut out = Vec::with_capacity(v.len() + 1);
    for b in v {
        if b.sort != Sort::User || !std::mem::take(&mut first) { out.push(b); continue; }
        // The longest, as one may end like another.
        match own.iter().filter(|t| b.text.ends_with(**t)).max_by_key(|t| t.len()) {
            Some(t) if t.len() < b.text.len() => { out.push(Bit::new(Sort::Note, tr("LiteMiyu 的说明"), b.text[..b.text.len() - t.len()].trim())); out.push(Bit::new(Sort::User, line(t), *t)); }
            _ => out.push(b),
        }
    }
    out
}
/// What's known of it from the conversation, since it was last packed.
fn guess(turns: &[Turn]) -> Vec<Bit> {
    let mut out = vec![];
    for t in turns {
        match &t.from {
            From::User { text, files } => {
                if !text.trim().is_empty() { out.push(Bit::new(Sort::User, line(text), text.as_str())); }
                for f in files { out.push(Bit::new(if f.picture { Sort::Picture } else { Sort::User }, f.said(), if f.picture { tr("图片的内容没有列出。") } else { "" })); }
            }
            From::Woke(v) => out.push(Bit::new(Sort::Note, v.first().map_or("", |s| s), v.join("\n"))),
            From::Nobody => {}
        }
        for p in &t.parts {
            match p {
                Part::Say(t) => out.push(Bit::new(Sort::Say, line(t), t.as_str())),
                Part::User(t, _) => out.push(Bit::new(Sort::User, line(t), t.as_str())),
                Part::Note { how: Tell::Packed, .. } => out.clear(),
                Part::Note { .. } => {}
                Part::Steps { v, .. } => for s in v {
                    let name = if s.about.is_empty() { s.name() } else { s.about.as_str() };
                    out.push(match s.kind { Kind::Think => Bit::new(Sort::Think, line(&s.text), s.text.as_str()), k => Bit { out: Some(s.text.clone()), ..Bit::new(match k { Kind::Command => Sort::Run, Kind::View => Sort::View, _ => Sort::Tool }, if k == Kind::Command { line(s.name()) } else { name.to_owned() }, s.command.as_str()) } });
                },
            }
        }
    }
    out
}
impl Context {
    pub fn of(id: &str, told: Option<&Value>, turns: &[Turn], used: u64) -> Self {
        let bits = told.map(whole).filter(|b| !b.is_empty()).map(|b| apart(b, turns));
        let sure = bits.is_some();
        let mut c = Context { of: id.into(), whole: sure, bits: bits.unwrap_or_else(|| guess(turns)), all: 0 };
        c.share(used);
        c
    }
    /// So many tokens there are in all, as the model has counted them. Each part is only an estimate, and together they're that.
    fn share(&mut self, used: u64) {
        let sum: f64 = self.bits.iter().map(Bit::weight).sum();
        let by = if used == 0 || sum == 0.0 || !self.whole && sum <= used as f64 { 1.0 } else { used as f64 / sum };
        // That far off it's about something else, such as before the first answer.
        let by = if self.whole && !(0.25..4.0).contains(&by) { 1.0 } else { by };
        for b in &mut self.bits { b.tokens = (b.weight() * by).round() as u64; }
        let own: u64 = self.bits.iter().map(|b| b.tokens).sum();
        if !self.whole && used > own { self.bits.insert(0, Bit { tokens: used - own, ..Bit::new(Sort::Rest, "", tr("现在的 LiteMiyu 还不能列出这一部分。它包括提示词、工具的说明，还有压缩以后的历史。\n\n这里的数字是总数减去其他部分得到的。")) }); }
        self.all = self.bits.iter().map(|b| b.tokens).sum::<u64>().max(1);
    }
    /// How much there is of each sort, and how many.
    pub fn sums(&self) -> Vec<(Sort, u64, usize)> { SORTS.iter().map(|s| { let v = self.bits.iter().filter(|b| b.sort == *s); (*s, v.clone().map(|b| b.tokens).sum(), v.count()) }).filter(|v| v.2 > 0).collect() }
}

/// How high a line is in the list of the window, and how many of a sort are listed at first.
const ITEM: f32 = 46.0;
const FEW: usize = 8;
/// So many turns have a bar.
const BARS: usize = 48;

impl App {
    fn dot(&self, s: Sort) -> El { el::el().size(8.0, 8.0).radius(2.5).fill(s.colour(self.is_dark())) }
    /// What's in the context, at the right.
    pub fn context(&self, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Some(s) = self.desk.current() else { return col() };
        let u = &s.usage;
        let mut e = col().w_full().grow(1.0).key("shelf").px(14.0).pb(18.0).scroll(self.panel.scroll.at);
        let Some(c) = self.ctx.as_ref().filter(|c| c.of == s.id) else { return e.child(self.nothing(if u.used == 0 { tr("说过一句话以后，这里会列出上下文里有什么") } else { tr("正在读取") }, None)); };
        let near = u.size > 0 && u.used * 800 >= u.size * u.line.unwrap_or(80) * 7;
        let used = if u.used > 0 { u.used } else { c.all };
        e = e.child(row().w_full().h(40.0).gap(8.0).center_y().child(text(context(used, u.size), l.t2, if near || u.bad { t.warn } else { t.ink }).bold().grow(1.0)).child(self.act_on(Some(Sign::Out), tr("原始内容"), "raw", Do::Raw(0)).hint(tr("按发送的顺序看每一部分的原文"))));
        // How full it is, and of what.
        let sums = c.sums();
        let room = w - 28.0;
        let of = u.size.max(used).max(1) as f32;
        let full = (used as f32 / of * room).clamp(4.0, room);
        let mut bar = row().h(10.0).w(room).radius(5.0).fill(t.soft).key("ctx-bar");
        for (s, n, _) in &sums { let wide = *n as f32 / c.all as f32 * full; if wide >= 0.5 { bar = bar.child(el::el().h(10.0).w(wide).fill(s.colour(self.is_dark())).key(format!("cb-{s:?}")).hint(tr!("{} 约 {}", s.name(), count(*n)))); } }
        if let Some(p) = u.line.filter(|_| u.size > 0) { bar = bar.child(el::el().size(2.0, 14.0).pin(Some(p as f32 / 100.0 * room - 1.0), Some(-2.0), None, None).fill(a(t.ink, 0.55))); }
        e = e.child(bar);
        let about = [u.line.filter(|_| u.size > 0).map(|p| tr!("到 {}% 自动压缩", p)), (u.folds > 0).then(|| tr!("已经压缩 {} 次", u.folds))].into_iter().flatten().collect::<Vec<_>>().join(SEP);
        if !about.is_empty() { e = e.child(row().pt(6.0).child(self.small(begun(about), t.faint))); }
        // Each sort, and what there is of it.
        let mut list = col().w_full().pt(10.0);
        for (s, n, many) in &sums {
            let open = self.ctx_open == Some(*s) && *s != Sort::Rest;
            let first = c.bits.iter().position(|b| b.sort == *s).unwrap_or(0);
            list = list.child(row().key(format!("cs-{s:?}")).label(s.name()).w_full().h(l.h32).px(8.0).gap(9.0).radius(l.r10).center_y().hover(t.over).on_press(if *s == Sort::Rest { Do::Raw(first) } else { Do::Sort(*s) })
                .child(self.dot(*s)).child(row().grow(1.0).gap(7.0).center_y().child(self.t(s.name(), t.ink)).children((*many > 1).then(|| self.small(many.to_string(), t.faint))))
                .child(self.small(count(*n), t.dim)).child(row().w(46.0).child(el::el().grow(1.0)).child(self.small(part(*n, c.all), t.faint))).child(self.sign(if *s == Sort::Rest { Sign::Right } else if open { Sign::Below } else { Sign::Right }, 12.0, t.faint)));
            if !open { continue; }
            let mut v: Vec<(usize, &Bit)> = c.bits.iter().enumerate().filter(|b| b.1.sort == *s).collect();
            v.sort_by_key(|b| std::cmp::Reverse(b.1.tokens));
            let most = if self.ctx_all { 200 } else { FEW };
            for (i, b) in v.iter().take(most) {
                let name = if b.name.is_empty() { s.name() } else { &b.name };
                list = list.child(row().key(format!("ci-{i}")).label(name).w_full().h(28.0).pl(25.0).pr(29.0).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Raw(*i)).child(text(name, l.t4, t.dim).cut(Cut::End).grow(1.0)).child(self.small(count(b.tokens), t.faint)));
            }
            if v.len() > most { list = list.child(row().h(28.0).pl(16.0).center_y().child(if self.ctx_all { self.small(tr!("另外 {} 项在“原始内容”里", v.len() - most), t.faint) } else { self.act_on(None, tr!("全部 {} 项", v.len()), "ctx-all", Do::SortAll) })); }
        }
        e = e.child(list).child(row().w_full().px(8.0).pt(6.0).child(text(if c.whole { tr("总数由模型报告，各部分是估算的。") } else { tr("总数由模型报告，各部分是按对话的内容估算的。") }, l.t4, t.faint).cut(Cut::Wrap(3)).line(l.t4 * 1.45)));
        // What each turn took.
        let turns: Vec<(u32, [u64; 3])> = s.turns.iter().filter_map(|t| Some((t.key, t.end.as_ref()?.took?))).filter(|t| t.1[0] + t.1[2] > 0).collect();
        if !turns.is_empty() || u.total > 0 { e = e.child(row().w_full().pt(20.0).pb(6.0).child(self.small(tr("用量"), t.faint))); }
        if turns.len() > 1 {
            let v = &turns[turns.len().saturating_sub(BARS)..];
            let most = v.iter().map(|t| t.1[0] + t.1[2]).max().unwrap_or(1).max(1) as f32;
            let wide = ((room + 2.0) / v.len() as f32 - 2.0).clamp(2.0, 14.0);
            let high = 64.0;
            let dark = self.is_dark();
            e = e.child(row().w(room).h(high).gap(2.0).children(v.iter().map(|(k, [i, c, o])| {
                let h = |n: u64| (n as f32 / most * high).max(if n > 0 { 1.0 } else { 0.0 });
                col().key(format!("cu-{k}")).w(wide).h(high).on_press(Do::Jump(*k)).hint(tr!("输入 {}，缓存命中 {}，输出 {}，点击跳到这一轮", count(*i), part(*c, (*i).max(1)), count(*o))).child(el::el().grow(1.0))
                    .child(col().w_full().radius(2.0).child(el::el().w_full().h(h(*o)).fill(Sort::Say.colour(dark))).child(el::el().w_full().h(h(i.saturating_sub(*c))).fill(Sort::User.colour(dark))).child(el::el().w_full().h(h(*c)).fill(a(Sort::User.colour(dark), 0.35))))
            })));
            let key = |c: Color, s: &str| row().gap(6.0).center_y().child(el::el().size(8.0, 8.0).radius(2.5).fill(c)).child(self.small(s, t.faint));
            e = e.child(row().pt(8.0).pb(6.0).gap(14.0).child(key(Sort::Say.colour(dark), tr("输出"))).child(key(Sort::User.colour(dark), tr("新的输入"))).child(key(a(Sort::User.colour(dark), 0.35), tr("缓存命中"))));
        }
        let pair = |k: &str, v: String| row().w_full().h(26.0).center_y().child(self.small(k, t.dim).grow(1.0)).child(self.small(v, t.ink));
        if u.total > 0 {
            e = e.child(pair(tr("共"), tr!("{} token", count(u.total)))).child(pair(tr("输入"), count(u.input))).child(pair(tr("输出"), count(u.output)));
            if u.input > 0 { e = e.child(pair(tr("缓存命中"), part(u.cached, u.input))); }
        }
        if !u.cost.is_empty() { e = e.child(pair(tr("花费"), u.cost.clone())); }
        if s.agent.is_none() && s.busy.is_none() { e = e.child(row().pt(16.0).gap(8.0).child(self.plain(tr_as("压缩上下文", "button"), Some(Sign::Zip), "ctx-zip", Do::Order("/compact"))).child(self.plain(tr_as("清空上下文", "button"), Some(Sign::Bin), "ctx-clear", Do::Order("/clear")))); }
        e
    }
    /// Those that are listed in the window, by where they are.
    pub fn raw_list(&self) -> Vec<usize> { let f = self.raw.filter; self.ctx.as_ref().map_or(vec![], |c| c.bits.iter().enumerate().filter(|(_, b)| f == 0 || b.part() == f).map(|b| b.0).collect()) }
    /// Where one of them is, in points, and how high the list is.
    pub fn raw_place(&self) -> (f32, f32) { let v = self.raw_list(); (v.iter().position(|i| *i == self.raw.at).unwrap_or(0) as f32 * ITEM, v.len() as f32 * ITEM) }
    /// Every part as it's sent, in a window over the rest.
    pub fn raw(&self, s: &Shape) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (w, h) = (1080f32.min(s.w - 40.0), 780f32.min(s.h - 40.0));
        let slim = w < 640.0;
        let side = if slim { 190.0 } else { 300.0 };
        let shut = || self.button(Sign::Close, l.h32, l.r6, 14.0, "no", tr("关闭（Esc）"), Do::No);
        let mut e = col().key("dialog").w(w).h(h).radius(l.r16).fill(crate::look::over(t.menu, t.view)).border(t.edge).shadow(40.0).on_press(Do::Nothing);
        let Some(c) = &self.ctx else { return self.shaded(e.child(row().w_full().padding(12.0).child(el::el().grow(1.0)).child(shut()))); };
        let v = self.raw_list();
        let has = |n: u8| n == 0 || c.bits.iter().any(|b| b.part() == n);
        let way = |n: u8, s: &'static str| row().key(format!("rf-{n}")).label(s).h(l.h32 - 4.0).px(if slim { 7.0 } else { 10.0 }).center_y().radius((l.r10 - 2.0).max(0.0)).on_press(Do::RawOnly(n)).child(self.small(s, if self.raw.filter == n { t.ink } else { t.dim }));
        let ways = row().padding(2.0).radius(l.r10).fill(t.soft).child(mark("raw-way", Some(&format!("rf-{}", self.raw.filter)), (l.r10 - 2.0).max(0.0), t.pick)).children([(0, tr("全部")), (1, tr("提示词")), (2, tr("工具")), (3, tr("对话"))].into_iter().filter(|n| has(n.0)).map(|(n, s)| way(n, s)));
        // Only those in sight are there.
        let room = h - 56.0 - 46.0;
        let at = self.raw.list.at;
        let from = ((at / ITEM).floor().max(0.0) as usize).min(v.len());
        let to = (from + (room / ITEM) as usize + 2).min(v.len());
        let list = col().w_full().h(room - 8.0).key("raw-list").px(8.0).scroll(at).child(el::el().w_full().h(from as f32 * ITEM)).children(v[from..to].iter().map(|i| {
            let b = &c.bits[*i];
            let on = *i == self.raw.at;
            let name = if b.name.is_empty() { b.sort.name() } else { &b.name };
            row().key(format!("ri-{i}")).label(name).w_full().h(ITEM).px(10.0).gap(10.0).radius(l.r10).center_y().fill(if on { t.pick } else { [0; 4] }).hover(t.over).on_press(Do::RawAt(*i)).child(self.dot(b.sort))
                .child(col().grow(1.0).child(self.t(name, t.ink)).child(row().w_full().child(self.small(b.sort.name(), t.faint).grow(1.0)).child(self.small(count(b.tokens), t.faint))))
        })).child(el::el().w_full().h((v.len() - to) as f32 * ITEM + 8.0));
        let left = col().w(side).h(h).child(row().w_full().h(56.0).pl(18.0).center_y().child(text(tr("原始内容"), l.t2, t.ink).bold())).child(row().w_full().h(46.0).pl(14.0).child(ways)).child(list);
        let b = c.bits.get(self.raw.at);
        let head = row().w_full().h(56.0).pl(18.0).pr(12.0).gap(8.0).center_y().child(match b {
            Some(b) => col().grow(1.0).child(text(if b.name.is_empty() { b.sort.name() } else { &b.name }, l.t3, t.ink).bold().cut(Cut::End)).child(self.small(tr!("{}{}约 {} token{}{} 个字符", b.sort.name(), SEP, count(b.tokens), SEP, b.text.chars().count() + b.out.as_ref().map_or(0, |o| o.chars().count())), t.faint)),
            None => col().grow(1.0),
        }).children(b.map(|_| self.button(Sign::Copy, l.h32, l.r6, 14.0, "raw-copy", tr("复制"), Do::RawCopy))).child(shut());
        e = e.child(row().w_full().h(h).child(left).child(el::el().w(1.0).h(h).fill(t.line)).child(col().grow(1.0).h(h).child(head).child(el::el().key("leaf").w_full().grow(1.0))));
        self.shaded(e)
    }
    /// Something over everything else, which is left by pressing beside it.
    pub fn shaded(&self, e: El) -> El { col().key("shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().fill(self.tone.shade).on_press(Do::No).child(e) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn seen(v: &[Bit]) -> Vec<String> { v.iter().map(|b| format!("{:?} {} {}{}", b.sort, b.name, b.text.replace('\n', "↵"), b.out.as_ref().map_or(String::new(), |o| format!(" → {o}")))).collect() }
    #[test]
    fn a_request_is_taken_apart_for_every_kind_of_interface() {
        let tool = json!({"name": "shell", "description": "跑", "parameters": {}});
        let chat = json!({"driver": "openai-chat", "request": {"messages": [{"role": "system", "content": "你是"}, {"role": "user", "content": "<env cwd=\"/x\"/>\n<command-ended id=\"j1\">\n好\n</command-ended>\n看看 <b>\n第二行"},
            {"role": "assistant", "reasoning_content": "想", "content": "先看", "tool_calls": [{"id": "a", "function": {"name": "shell", "arguments": "{\"command\":\"ls\",\"description\":\"列出\"}"}}, {"id": "b", "function": {"name": "view", "arguments": "{\"path\":\"图\"}"}}]},
            {"role": "tool", "tool_call_id": "b", "content": "空"}, {"role": "tool", "tool_call_id": "a", "content": "一"}, {"role": "user", "content": [{"type": "text", "text": "\n<image name=\"图片 1\" path=\"/a\">\n"}, {"type": "image_url", "image_url": {"url": ""}}, {"type": "text", "text": "</image>\n这张"}]}], "tools": [{"type": "function", "function": tool}]}});
        let want = ["Prompt 你是 你是", "Tools shell 跑↵↵{}", "Note 环境 <env cwd=\"/x\"/>", "Note 后台命令结束 <command-ended id=\"j1\">↵好↵</command-ended>", "User 看看 <b> 看看 <b>↵第二行", "Think 想 想", "Say 先看 先看", "Run 列出 ls↵↵{↵  \"description\": \"列出\"↵} → 一", "View 图 {↵  \"path\": \"图\"↵} → 空", "User 这张 这张", "Picture 图片 1 图片的内容没有列出。"];
        assert_eq!(seen(&whole(&chat)), want);
        let responses = json!({"request": {"input": [{"role": "system", "content": "你是"}, {"role": "user", "content": "看看"}, {"type": "reasoning", "summary": [{"text": "想"}], "encrypted_content": "密"}, {"type": "function_call", "call_id": "a", "name": "shell", "arguments": "{\"command\":\"ls\"}"}, {"type": "function_call_output", "call_id": "a", "output": [{"type": "input_text", "text": "一"}, {"type": "input_image", "image_url": ""}]}, {"role": "assistant", "content": "好"}], "tools": [tool]}});
        assert_eq!(seen(&whole(&responses)), ["Prompt 你是 你是", "Tools shell 跑↵↵{}", "User 看看 看看", "Think 想 想", "Run ls ls↵↵{} → 一", "Say 好 好", "Picture 图片 图片的内容没有列出。"]);
        let anthropic = json!({"request": {"system": [{"type": "text", "text": "你是"}], "messages": [{"role": "user", "content": [{"type": "text", "text": "<conversation-checkpoint>\n早\n</conversation-checkpoint>\n看看"}]}, {"role": "assistant", "content": [{"type": "thinking", "thinking": "想", "signature": "x"}, {"type": "tool_use", "id": "a", "name": "别的", "input": {"n": 1}}]}, {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "a", "content": "一"}, {"type": "text", "text": "接着"}]}], "tools": [{"name": "shell", "description": "跑", "input_schema": {}}]}});
        assert_eq!(seen(&whole(&anthropic)), ["Prompt 你是 你是", "Tools shell 跑↵↵{}", "Past 压缩以后的历史 <conversation-checkpoint>↵早↵</conversation-checkpoint>", "User 看看 看看", "Think 想 想", "Tool 别的 {↵  \"n\": 1↵} → 一", "User 接着 接着"]);
        let mut turns = vec![];
        crate::talk::take(&mut turns, &json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "第二行"}}), false);
        assert_eq!(seen(&apart(whole(&chat), &turns))[4..6], ["Note LiteMiyu 的说明 看看 <b>", "User 第二行 第二行"]);
        let c = Context::of("a", Some(&chat), &[], 2000);
        assert!(c.whole && c.all.abs_diff(2000) < 12, "{}", c.all);
    }
    #[test]
    fn without_it_the_rest_is_the_rest() {
        let mut turns = vec![];
        for (what, more) in [("user_message_chunk", "旧的"), ("agent_message_chunk", "好")] { crate::talk::take(&mut turns, &json!({"sessionUpdate": what, "content": {"type": "text", "text": more}}), false); }
        let c = Context::of("a", None, &turns, 1000);
        assert_eq!((c.whole, c.all, c.bits.iter().map(|b| b.sort).collect::<Vec<_>>()), (false, 1000, vec![Sort::Rest, Sort::User, Sort::Say]));
        // More was said than what's left of it, so all of it is less.
        let c = Context::of("a", None, &turns, 7);
        assert!(c.all <= 8 && c.bits.len() == 2);
        assert_eq!(Context::of("a", None, &[], 0).sums(), []);
    }
}
