//! Menus: what's in them, how large they are, and how they look.

use qingqi::el::{self, Color, Cut, col, row, text};
use qingqi::font::Style;
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::window::Side;

use crate::app::Do;
use crate::desk::{Choice, Preset, Session};
use crate::keep::{Keep, short};
use crate::look::{Look, Tone};
use crate::signs::{Sign, Signs};
use crate::talk::count;

type El = el::El<Do>;

#[derive(Clone, PartialEq, Debug)]
pub enum Cmd { Pin(String), Rename(String), CopyId(String), Delete(String), Model(String), Effort(String), Dir(String), OtherDir, Preset(String), /** It's written into the field. */ Slash(String), /** It's sent at once. */ Say(&'static str), Files, Pictures, Copy, All(/** Of the field, not of the conversation. */ bool), Paste, Show(String), CopyDir(String), NewIn(String), Project(String) }
#[derive(Clone, PartialEq, Debug)]
pub struct Entry { pub label: String, pub sign: Option<Sign>, /** A letter instead of that. */ pub logo: Option<char>, /** At the right: a key, or what there is to say about it. */ pub key: String, /** It's one of several, and whether it's the one. */ pub tick: Option<bool>, pub bad: bool, pub off: bool, pub cmd: Cmd }
#[derive(Clone, PartialEq, Debug)]
pub enum Row { Do(Entry), Head(String), Line, Pair(String, String), Meter(f32, bool), Some(Vec<(String, bool, Cmd)>) }
/// What a menu was opened by.
#[derive(Clone, PartialEq, Debug)]
pub enum From { /** The button with this key. */ Button(String), Place, /** What's being written. */ Words }

pub struct Menu { /** Tells one from the next. */ pub id: u64, pub from: From, pub at: [f32; 4], pub side: Side, pub rows: Vec<Row>, /** What's chosen with the keys. */ pub at_row: Option<usize>, /** What's looked for, if that can be done in it. */ pub find: Option<String>, pub least: f32, pub size: Option<(f32, f32)>, pub scroll: Scroll, pub wanted: bool }

fn entry(label: impl Into<String>, sign: Sign, cmd: Cmd) -> Row { Row::Do(Entry { label: label.into(), sign: Some(sign), logo: None, key: String::new(), tick: None, bad: false, off: false, cmd }) }
fn tick(label: impl Into<String>, on: bool, cmd: Cmd) -> Row { Row::Do(Entry { label: label.into(), sign: None, logo: None, key: String::new(), tick: Some(on), bad: false, off: false, cmd }) }
fn with(r: Row, f: impl FnOnce(&mut Entry)) -> Row { let Row::Do(mut e) = r else { return r }; f(&mut e); Row::Do(e) }

pub fn session(s: &Session, k: &Keep) -> Vec<Row> {
    let id = s.id.clone();
    let busy = s.busy.is_some();
    vec![entry(if k.pins.contains(&id) { "取消置顶" } else { "置顶" }, Sign::Pin, Cmd::Pin(id.clone())), with(entry("重命名…", Sign::Pen, Cmd::Rename(id.clone())), |e| e.off = busy), entry("复制会话编号", Sign::Copy, Cmd::CopyId(id.clone())), Row::Line, with(entry("删除…", Sign::Bin, Cmd::Delete(id)), |e| e.bad = true)]
}
/// The letter a model goes by.
pub fn letter(model: &str) -> char { model.rsplit('/').next().unwrap_or(model).chars().find(|c| c.is_alphanumeric()).map_or('?', |c| c.to_uppercase().next().unwrap_or(c)) }
/// So many models can be looked through at once.
const MANY: usize = 12;
pub fn models(m: &Choice, e: &Choice, find: &str) -> Vec<Row> {
    let mut v = vec![];
    let mut of: Option<&str> = None;
    let f = find.trim().to_lowercase();
    for (value, name, about) in m.all.iter().filter(|m| f.is_empty() || m.0.to_lowercase().contains(&f) || m.1.to_lowercase().contains(&f)) {
        if of != Some(about) && !about.is_empty() { v.push(Row::Head(about.clone())); }
        of = Some(about);
        v.push(with(tick(name, *value == m.now, Cmd::Model(value.clone())), |e| e.logo = Some(letter(name))));
    }
    if v.is_empty() { v.push(Row::Head(if m.all.is_empty() { "没有可以选择的模型".into() } else { "没有找到".into() })); }
    if !e.all.is_empty() && f.is_empty() {
        v.extend([Row::Line, Row::Head("思考强度".into())]);
        // A few fit side by side.
        if e.all.len() <= 5 { v.push(Row::Some(e.all.iter().map(|(v, n, _)| (n.clone(), *v == e.now, Cmd::Effort(v.clone()))).collect())); } else { v.extend(e.all.iter().map(|(v, n, _)| tick(n, *v == e.now, Cmd::Effort(v.clone())))); }
    }
    v
}
pub fn is_long(m: &Choice) -> bool { m.all.len() > MANY }
pub fn dirs(now: &str, k: &Keep) -> Vec<Row> {
    let mut all: Vec<&String> = k.dirs.iter().collect();
    all.extend(k.projects.iter().filter(|p| !k.dirs.contains(p)));
    let home = qingqi::home().to_string_lossy().into_owned();
    if !all.contains(&&home) { all.push(&home); }
    let mut v: Vec<Row> = all.iter().take(14).map(|d| tick(short(d), *d == now, Cmd::Dir((*d).clone()))).collect();
    v.extend([Row::Line, entry("选择其他目录…", Sign::Dir, Cmd::OtherDir)]);
    v
}
pub fn dir(d: &str, k: &Keep) -> Vec<Row> { vec![entry("在这里新建会话", Sign::Plus, Cmd::NewIn(d.into())), entry("打开目录", Sign::Dir, Cmd::Show(d.into())), entry("复制路径", Sign::Copy, Cmd::CopyDir(d.into())), Row::Line, entry(if k.projects.iter().any(|p| p == d) { "从项目里移除" } else { "添加到项目" }, Sign::Dirs, Cmd::Project(d.into()))] }
pub fn presets(v: &[Preset], now: &str) -> Vec<Row> { v.iter().map(|p| tick(&p.name, p.id == now, Cmd::Preset(p.id.clone()))).collect() }
pub fn attach() -> Vec<Row> { vec![entry("添加文件…", Sign::File, Cmd::Files), entry("添加图片…", Sign::Pic, Cmd::Pictures)] }
pub fn usage(s: &Session) -> Vec<Row> {
    let u = &s.usage;
    let mut v = vec![Row::Pair("上下文".into(), if u.size > 0 { format!("{} / {}", count(u.used), count(u.size)) } else { count(u.used) })];
    if u.size > 0 { let p = u.used as f32 / u.size as f32; v.push(Row::Meter(p, p >= 0.7)); }
    v.push(Row::Pair("自动压缩".into(), u.line.map_or("已关闭".into(), |l| format!("用到 {l}% 时"))));
    v.push(Row::Pair("用量".into(), format!("{} token", count(u.total))));
    if !u.cost.is_empty() { v.push(Row::Pair("费用".into(), u.cost.clone())); }
    let off = s.busy.is_some();
    v.extend([Row::Line, with(entry("压缩上下文", Sign::Zip, Cmd::Say("/compact")), |e| e.off = off), with(entry("清空上下文", Sign::Bin, Cmd::Say("/clear")), |e| e.off = off)]);
    v
}
pub fn slash(commands: &[(String, String)], begun: &str) -> Vec<Row> { commands.iter().filter(|c| format!("/{}", c.0).starts_with(begun)).map(|(c, about)| Row::Do(Entry { label: format!("/{c}"), sign: None, logo: None, key: about.clone(), tick: None, bad: false, off: false, cmd: Cmd::Slash(format!("/{c} ")) })).collect() }
pub fn words(sel: bool, field: bool) -> Vec<Row> { let mut v = vec![with(entry("复制", Sign::Copy, Cmd::Copy), |e| { e.off = !sel; e.key = "Ctrl+C".into(); })]; if field { v.push(with(entry("粘贴", Sign::File, Cmd::Paste), |e| e.key = "Ctrl+V".into())); } v.push(with(entry("全选", Sign::Chats, Cmd::All(field)), |e| e.key = "Ctrl+A".into())); v }

const EDGE: f32 = 6.0;
impl Menu {
    /// The next one in this direction that can be chosen, around the ends.
    pub fn step(&mut self, by: isize) {
        let n = self.rows.len() as isize;
        let from = self.at_row.map_or(if by > 0 { -1 } else { n }, |i| i as isize);
        if let Some(i) = (1..=n).map(|k| (from + by * k).rem_euclid(n) as usize).find(|i| matches!(&self.rows[*i], Row::Do(e) if !e.off)) { self.at_row = Some(i); self.wanted = true; }
    }
    pub fn cmd(&self, i: usize, j: usize) -> Option<Cmd> { match self.rows.get(i)? { Row::Do(e) if !e.off => Some(e.cmd.clone()), Row::Some(v) => v.get(j).map(|v| v.2.clone()), _ => None } }
    fn high(&self, l: &Look) -> f32 { self.rows.iter().map(|r| row_high(r, l)).sum::<f32>() + if self.find.is_some() { l.h38 + 4.0 } else { 0.0 } + EDGE * 2.0 }
    /// How large it is, in a window this high.
    pub fn measure(&mut self, p: &mut Painter, k: f32, l: &Look, window: f32) {
        if self.size.is_some() { return; }
        let mut wide = |s: &str, size: f32| p.line(s, Style { size: (size * k * 64.0) as i32, bold: false, mono: false }).width / k;
        let w = self.rows.iter().map(|r| match r {
            Row::Do(e) => wide(&e.label, l.t3) + if e.key.is_empty() { 0.0 } else { 24.0 + wide(&e.key, l.t4) } + if e.sign.is_some() || e.tick.is_some() { 26.0 } else { 0.0 } + if e.logo.is_some() { 28.0 } else { 0.0 } + 20.0,
            Row::Head(s) => wide(s, l.t4) + 20.0,
            Row::Pair(a, b) => (wide(a, l.t3) + wide(b, l.t3) + 40.0).max(270.0),
            Row::Some(v) => v.iter().map(|v| wide(&v.0, l.t3) + 24.0).sum::<f32>() + 16.0,
            _ => 0.0,
        }).fold(self.least, f32::max).ceil() + EDGE * 2.0;
        let all = self.high(l);
        let h = all.min((window - 40.0).clamp(160.0, 520.0));
        self.size = Some((w.clamp(190.0, 520.0), h));
        self.scroll.fit(h, all);
        self.wanted = true;
    }
    pub fn view(&mut self, k: f32, l: &Look, t: &Tone, signs: &Signs, h: f32) -> El {
        let all = self.high(l);
        let head = if self.find.is_some() { l.h38 + 4.0 } else { 0.0 };
        self.scroll.fit(h - head, all - head);
        if std::mem::take(&mut self.wanted) && let Some(i) = self.at_row.or(self.rows.iter().position(|r| matches!(r, Row::Do(e) if e.tick == Some(true)))) { let y: f32 = self.rows[..i].iter().map(|r| row_high(r, l)).sum::<f32>() + EDGE; self.scroll.show(y, l.h32, 30.0); }
        let pic = |s: Sign, size: f32, c: Color| qingqi::el::picture(Some(signs.get(s, (size * k).round() as u32)), size, c);
        let say = |s: &str, size: f32, c: Color| text(s, size, c).cut(Cut::End);
        let mut e = col().key("menu").radius(l.r16).fill(t.menu).border(t.edge).shadow(28.0).on_press(Do::Nothing);
        if let Some(f) = &self.find {
            e = e.child(row().h(head).w_full().px(EDGE).pt(EDGE).child(row().w_full().h(l.h38 - 4.0).radius(l.r10).fill(t.soft).px(10.0).center_y().child(if f.is_empty() { say("输入名称查找", l.t3, t.faint) } else { say(f, l.t3, t.ink) })));
        }
        let over = self.scroll.most() > 0.5;
        e.child(col().key("menu-rows").w_full().h(h - head).px(EDGE).py(EDGE).scroll(if over { self.scroll.at } else { 0.0 }).children(self.rows.iter().enumerate().map(|(i, r)| match r {
            Row::Line => col().h(9.0).w_full().px(10.0).pt(4.0).child(el::el().h(1.0).w_full().fill(t.line)),
            Row::Head(s) => row().h(28.0).w_full().px(10.0).pt(4.0).center_y().child(say(s, l.t4, t.dim)),
            Row::Pair(a, b) => row().h(28.0).w_full().px(11.0).gap(12.0).center_y().child(say(a, l.t3, t.dim).grow(1.0)).child(text(b.as_str(), l.t3, t.ink)),
            Row::Meter(v, high) => col().h(18.0).w_full().px(11.0).pt(5.0).child(row().h(5.0).w_full().radius(2.5).fill(t.soft).child(el::el().h(5.0).w_full().grow(v.clamp(0.0, 1.0)).radius(2.5).fill(if *high { t.warn } else { t.accent })).child(el::el().h(5.0).grow(1.0 - v.clamp(0.0, 1.0)))),
            Row::Some(v) => row().h(l.h32 + 10.0).w_full().px(6.0).py(3.0).center_y().child(row().w_full().h(l.h32 + 4.0).radius(l.r10).fill(t.soft).padding(2.0).children(v.iter().enumerate().map(|(j, (s, on, _))| row().key(format!("entry-{i}-{j}")).grow(1.0).h_full().center().radius((l.r10 - 2.0).max(0.0)).fill(if *on { t.pick } else { [0; 4] }).hover(t.over).on_press(Do::Entry(i, j)).child(text(s.as_str(), l.t3, if *on { t.ink } else { t.dim }))))),
            Row::Do(e) => {
                let c = if e.off { [t.faint[0], t.faint[1], t.faint[2], t.faint[3] / 2] } else if e.bad { t.bad } else { t.ink };
                let mut o = row().h(l.h32).w_full().px(10.0).gap(10.0).center_y().radius(l.r10).fill(if self.at_row == Some(i) { t.over } else { [0; 4] });
                if !e.off { o = o.key(format!("entry-{i}-0")).label(e.label.as_str()).hover(t.over).on_press(Do::Entry(i, 0)); }
                if let Some(s) = e.sign { o = o.child(pic(s, 16.0, c)); }
                if let Some(g) = e.logo { o = o.child(logo(g, l, t)); }
                if e.tick.is_some() && e.logo.is_none() { o = o.child(if e.tick == Some(true) { pic(Sign::Tick, 16.0, c) } else { el::el().size(16.0, 16.0) }); }
                o = o.child(say(&e.label, l.t3, c).grow(1.0));
                if !e.key.is_empty() { o = o.child(text(e.key.as_str(), l.t4, t.dim)); }
                if e.logo.is_some() && e.tick == Some(true) { o = o.child(pic(Sign::Tick, 16.0, c)); }
                o
            }
        })))
    }
}
fn row_high(r: &Row, l: &Look) -> f32 { match r { Row::Do(_) => l.h32, Row::Head(_) | Row::Pair(..) => 28.0, Row::Line => 9.0, Row::Meter(..) => 18.0, Row::Some(_) => l.h32 + 10.0 } }
pub fn logo(c: char, l: &Look, t: &Tone) -> El { row().size(18.0, 18.0).radius(l.r6).fill(t.soft).center().child(text(c.to_string(), l.t4, t.ink).bold()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_cannot_be_chosen_is_passed_over() {
        let mut s = Session::default(); (s.id, s.busy) = ("a".into(), Some(std::time::Instant::now()));
        let mut m = Menu { id: 1, from: From::Place, at: [0.0; 4], side: Side::Below, rows: session(&s, &Keep::default()), at_row: None, find: None, least: 0.0, size: None, scroll: Scroll::default(), wanted: false };
        let mut v = vec![];
        for _ in 0..4 { m.step(1); v.push(m.at_row.unwrap()); }
        m.step(-1);
        assert_eq!((v, m.at_row, m.cmd(1, 0), m.cmd(3, 0), m.cmd(9, 0)), (vec![0, 2, 4, 0], Some(4), None, None, None));
    }
    #[test]
    fn models_are_grouped_and_found() {
        let m = Choice { now: "b/y".into(), all: [("a/x", "x", "甲"), ("b/y", "y", "乙"), ("b/zed", "Zed", "乙")].map(|(a, b, c)| (a.into(), b.into(), c.into())).into() };
        let e = Choice { now: "high".into(), all: vec![("high".into(), "高".into(), String::new())] };
        assert_eq!((models(&m, &e, "").len(), models(&m, &e, "ZE").len(), models(&m, &e, "q").len(), models(&Choice::default(), &Choice::default(), "").len()), (8, 2, 1, 1));
        assert_eq!([letter("a/glm-4"), letter("b/Kimi"), letter("")], ['G', 'K', '?']);
    }
}
