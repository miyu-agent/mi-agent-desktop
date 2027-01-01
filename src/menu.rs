//! Menus: what's in them, how large they are, and how they look.

use std::path::{Path, PathBuf};

use qingqi::el::{self, Color, Cut, col, row, text};
use qingqi::area::{Area, Ink, Set};
use qingqi::edit::TextEdit;
use qingqi::font::Style;
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::keys::Key;
use qingqi::window::Side;

use crate::app::Do;
use crate::desk::{Choice, Preset, Session, Timer};
use crate::git::{Found, Git};
use crate::keep::{Keep, short};
use crate::look::{Look, Tone};
use crate::signs::{Sign, Signs};
use crate::say::{SEP, clock, count, part};
use crate::words::{tr, zh};

type El = el::El<Do>;

#[derive(Clone, PartialEq, Debug)]
pub enum Cmd { /** Goes to a line of a file in the user's editor. */ Edit(std::path::PathBuf, u32), /** Goes where a link leads. */ Follow(String), Pin(String), Rename(String), CopyId(String), Delete(String), PinAll, DeleteAll, Model(String), Effort(String), Dir(String), OtherDir, Preset(String), /** It's written into the field. */ Slash(String), /** It's sent at once. */ Say(&'static str), Files, Copy, /** A picture itself. */ CopyPicture(PathBuf), SavePicture(PathBuf), Large(PathBuf), Outside(PathBuf), Link(String), All(/** Of the field, not of the conversation. */ bool), Paste, Show(String), CopyDir(String), NewIn(String), Project(String), StopTimer(String), /** What this program does itself, by its name. */ Own(&'static str), /** Goes to another branch, or begins one. */ Switch(String), NewBranch(String), /** One of a list among the settings. */ Set(crate::settings::Press), /** Something in the guide. */ Guide(crate::guide::Press), /** All that isn't committed. */ Changes, Export, /** The same as a press on something. */ Do(Do), /** Something on the browser page. */ Web(crate::webview::Act) }
#[derive(Clone, PartialEq, Debug)]
pub struct Entry { pub label: String, pub sign: Option<Sign>, /** At the right: a key, or what there is to say about it. */ pub key: String, /** It's one of several, and whether it's the one. */ pub tick: Option<bool>, pub bad: bool, pub off: bool, pub cmd: Cmd }
#[derive(Clone, PartialEq, Debug)]
pub enum Row { Do(Entry), Head(String), Line, Pair(String, String), Meter(f32, bool), /** Text, and how many lines of it are in sight, once that's known. */ Words(String, f32) }
/// What a menu was opened by.
#[derive(Clone, PartialEq, Debug)]
pub enum From { /** The button with this key. */ Button(String), Place, /** What's being written. */ Words }

/// What it is, and what there is to choose from, with the one that's chosen.
pub type Foot = (&'static str, Vec<(String, bool, Cmd)>);

pub struct Menu { /** Tells one from the next. */ pub id: u64, pub from: From, pub at: [f32; 4], pub side: Side, pub rows: Vec<Row>, /** The text among them, if there's one: all of it can be read and copied, and a long one goes up and down by itself. */ pub text: Option<Box<Area>>, /** What's chosen with the keys. */ pub at_row: Option<usize>, /** What's looked for, if that can be done in it. */ pub find: Option<TextEdit>, /** It's about neither models nor branches. */ pub plain: bool, /** What's always in sight below the rest: what it is, and the choices, which are in a menu beside it. */ pub foot: Option<Foot>, /** That one, once it's open. */ pub sub: Option<Box<Menu>>, /** This is such a one. */ under: bool, /** Others that it's as wide as if they were in it too, so that it stays as wide while something is looked for. */ pub also: Vec<Row>, /** Which list it is, one after the other: what's chosen doesn't slide from one to the next. */ list: u32, /** No more of the rows than this are in sight at once, in points. */ pub most: f32, /** What's chosen comes into sight step by step. */ rolls: bool, /** It has begun to. */ pub goes: bool, pub least: f32, pub size: Option<(f32, f32)>, pub scroll: Scroll, pub wanted: bool }

pub fn entry(label: impl Into<String>, sign: Sign, cmd: Cmd) -> Row { Row::Do(Entry { label: label.into(), sign: Some(sign), key: String::new(), tick: None, bad: false, off: false, cmd }) }
fn tick(label: impl Into<String>, on: bool, cmd: Cmd) -> Row { Row::Do(Entry { label: label.into(), sign: None, key: String::new(), tick: Some(on), bad: false, off: false, cmd }) }
pub fn with(r: Row, f: impl FnOnce(&mut Entry)) -> Row { let Row::Do(mut e) = r else { return r }; f(&mut e); Row::Do(e) }

pub fn session(s: &Session, k: &Keep) -> Vec<Row> {
    let id = s.id.clone();
    vec![entry(if k.pins.contains(&id) { tr("取消置顶") } else { tr("置顶") }, Sign::Pin, Cmd::Pin(id.clone())), entry(tr("重命名…"), Sign::Pen, Cmd::Rename(id.clone())), entry(tr("复制会话编号"), Sign::Copy, Cmd::CopyId(id.clone())), Row::Line, with(entry(tr("删除…"), Sign::Bin, Cmd::Delete(id)), |e| e.bad = true)]
}
/// The same for several at once.
pub fn several(v: &[String], k: &Keep) -> Vec<Row> { vec![entry(if v.iter().all(|i| k.pins.contains(i)) { tr("取消置顶") } else { tr("置顶") }, Sign::Pin, Cmd::PinAll), Row::Line, with(entry(&tr!("删除 {} 个会话…", v.len()), Sign::Bin, Cmd::DeleteAll), |e| e.bad = true)] }
/// So many models can be looked through at once.
const MANY: usize = 12;
/// What's compared when something is looked for: `opus 5.5` is `claude-opus-5-5` too.
pub fn bare(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
/// Those that stand for whichever model was chosen for them. mi lists them first.
fn is_tier(value: &str) -> bool { value.starts_with('@') }
pub fn models(m: &Choice, find: &str) -> Vec<Row> {
    let mut v = vec![];
    let mut of: Option<&str> = None;
    let f = bare(find);
    for (value, name, about) in m.all.iter().filter(|m| f.is_empty() || bare(&m.0).contains(&f) || bare(&m.1).contains(&f) || is_tier(&m.0) && bare(&m.2).contains(&f)) {
        let tier = is_tier(value);
        let head = if tier { "" } else { about.as_str() };
        if of != Some(head) { if !head.is_empty() { v.push(Row::Head(head.into())); } else if !v.is_empty() { v.push(Row::Line); } }
        of = Some(head);
        v.push(with(tick(name, *value == m.now, Cmd::Model(value.clone())), |e| if tier { e.key = about.rsplit('/').next().unwrap_or_default().into(); }));
    }
    if v.is_empty() { v.push(Row::Head(if m.all.is_empty() { tr("暂无可用模型").into() } else { tr("无匹配的模型").into() })); }
    v
}
pub fn efforts(e: &Choice) -> Option<Foot> { (!e.all.is_empty()).then(|| (tr("思考强度"), e.all.iter().map(|(v, n, _)| (n.clone(), *v == e.now, Cmd::Effort(v.clone()))).collect())) }
pub fn is_long(m: &Choice) -> bool { m.all.len() > MANY }
pub fn dirs(now: &str, k: &Keep) -> Vec<Row> {
    let mut all: Vec<&String> = k.dirs.iter().collect();
    all.extend(k.projects.iter().filter(|p| !k.dirs.contains(p)));
    let home = qingqi::home().to_string_lossy().into_owned();
    if !all.contains(&&home) { all.push(&home); }
    let mut v: Vec<Row> = all.iter().take(14).map(|d| tick(short(d), *d == now, Cmd::Dir((*d).clone()))).collect();
    v.extend([Row::Line, entry(tr("选择其他目录…"), Sign::Dir, Cmd::OtherDir)]);
    v
}
pub fn dir(d: &str, k: &Keep) -> Vec<Row> { vec![entry(tr("在此新建会话"), Sign::Plus, Cmd::NewIn(d.into())), entry(tr("打开目录"), Sign::Dir, Cmd::Show(d.into())), entry(tr("复制路径"), Sign::Copy, Cmd::CopyDir(d.into())), Row::Line, entry(if k.projects.iter().any(|p| p == d) { tr("从项目中移除") } else { tr("添加到项目") }, Sign::Dirs, Cmd::Project(d.into()))] }
pub fn presets(v: &[Preset], now: &str) -> Vec<Row> { v.iter().map(|p| tick(&p.name, p.id == now, Cmd::Preset(p.id.clone()))).collect() }
/// `said` is whether there's something in the conversation.
pub fn attach(said: bool) -> Vec<Row> { vec![entry(tr("添加附件…"), Sign::Clip, Cmd::Files), Row::Line, with(entry(tr("导出会话…"), Sign::Out, Cmd::Export), |e| e.off = !said)] }
/// The branches there are, those that were used last first, and what's typed as a new one.
pub fn branches(g: &Git, find: &str) -> Vec<Row> {
    let r = match &g.found { Some(Found::Repo(r)) => r, Some(Found::Bad(e)) => return vec![Row::Words(e.trim().into(), 0.0)], Some(Found::None) => return vec![Row::Head(tr("不是 Git 仓库").into())], None => return vec![Row::Head(tr("正在读取").into())] };
    let f = find.trim();
    let has = |b: &&String| f.is_empty() || b.to_lowercase().contains(&f.to_lowercase());
    let mut v: Vec<Row> = r.branches.iter().filter(has).map(|b| tick(b, *b == r.branch, Cmd::Switch(b.clone()))).collect();
    let far: Vec<Row> = r.far.iter().filter(|b| !b.split_once('/').is_some_and(|(_, n)| r.branches.iter().any(|l| l == n))).filter(has).map(|b| tick(b, false, Cmd::Switch(b.clone()))).collect();
    if !far.is_empty() { v.push(Row::Head(tr("仅在远程仓库").into())); v.extend(far); }
    if !f.is_empty() && !r.branches.iter().any(|b| b == f) { if !v.is_empty() { v.push(Row::Line); } v.push(entry(tr!("新建分支 {}", f), Sign::Plus, Cmd::NewBranch(f.into()))); }
    let n = r.staged.len() + r.files.len();
    if f.is_empty() && n > 0 { if !v.is_empty() { v.push(Row::Line); } v.push(with(entry(tr("未提交的改动"), Sign::Diff, Cmd::Changes), |e| e.key = tr!("{} 个文件", n))); }
    v
}
/// The branches that the one here could come after.
pub fn onto(g: &Git, find: &str) -> Vec<Row> {
    let Some(r) = g.repo() else { return vec![Row::Head(tr("正在读取").into())] };
    let f = find.trim().to_lowercase();
    let has = |b: &&String| f.is_empty() || b.to_lowercase().contains(&f);
    let row = |b: &String| entry(b, Sign::Branch, Cmd::Do(Do::Git(crate::changes::Go::Rebase(b.clone()))));
    let mut v: Vec<Row> = r.branches.iter().filter(|b| **b != r.branch).filter(has).map(row).collect();
    let far: Vec<Row> = r.upstream.iter().chain(r.far.iter().filter(|b| Some(*b) != r.upstream.as_ref())).filter(has).map(row).collect();
    if !far.is_empty() { v.push(Row::Head(tr("远程仓库").into())); v.extend(far); }
    if v.is_empty() { v.push(Row::Head(tr("无匹配的分支").into())); }
    v
}
pub fn usage(s: &Session) -> Vec<Row> {
    let u = &s.usage;
    let pair = |a: &str, b: String| Row::Pair(a.into(), b);
    let mut v = vec![pair(tr("上下文"), if u.size > 0 { tr!("{} / {}（{}）", count(u.used), count(u.size), part(u.used, u.size)) } else { count(u.used) })];
    if u.size > 0 { let p = u.used as f32 / u.size as f32; v.push(Row::Meter(p, p * 100.0 >= u.line.unwrap_or(80) as f32 * 0.875)); }
    if let Some(w) = crate::say::window(u.set, u.usual) { v.push(pair(tr("上下文窗口"), w)); } else if u.size == 0 && u.tells { v.push(pair(tr("上下文窗口"), tr("未知，可用 /context 200k 设置").into())); }
    if let Some(s) = crate::say::smaller(u.set, u.size) { v.push(Row::Words(s, 0.0)); }
    let folds = if u.folds > 0 { tr!("已压缩或清空 {} 次", u.folds) } else { String::new() };
    let line = u.line.map(|l| tr!("到 {}% 自动压缩", l)).unwrap_or_default();
    let both = [folds, line].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(SEP);
    if !both.is_empty() { v.push(pair(tr("压缩"), both)); }
    if u.total > 0 {
        v.push(pair(tr("用量"), tr!("共 {} token", count(u.total))));
        v.push(pair("", tr!("输入 {}{}输出 {}", count(u.input), SEP, count(u.output))));
        if u.input > 0 { v.push(pair(tr("缓存命中"), part(u.cached, u.input))); }
    }
    if !u.cost.is_empty() { v.push(pair(tr("花费"), u.cost.clone())); }
    let off = s.busy.is_some();
    v.extend([Row::Line, with(entry(tr("压缩上下文"), Sign::Zip, Cmd::Say("/compact")), |e| e.off = off), with(entry(tr("清空上下文"), Sign::Bin, Cmd::Say("/clear")), |e| e.off = off)]);
    v
}
/// When, and what's to be done then.
pub fn timer(id: &str, t: &Timer) -> Vec<Row> {
    let pair = |a: &str, b: String| Row::Pair(a.into(), b);
    let mut v = vec![Row::Head(if t.once { tr("定时触发") } else { tr("循环") }.into()), Row::Words(if t.what.is_empty() { tr("由 AI 决定").into() } else { t.what.clone() }, 0.0), Row::Line];
    v.push(pair(tr("下一次"), t.next.map_or(tr("未确定").into(), |n| crate::view::moment(n, true))));
    if !t.once { v.push(pair(tr("间隔"), t.every.map_or(tr("由 AI 决定").into(), |s| if s.is_multiple_of(3600) { format!("{}h", s / 3600) } else if s.is_multiple_of(60) { format!("{}m", s / 60) } else { clock(s) }))); v.push(pair(tr("已执行"), tr!("{} 次", t.count))); }
    v.extend([Row::Line, entry(if t.once { tr("停止定时触发") } else { tr("停止循环") }, Sign::Close, Cmd::StopTimer(id.into()))]);
    v
}
/// What's typed after a `/`, as in mi's terminal, in its order and its words: other names for it, whether there has to be a session, and whether mi itself does it.
pub struct Own { pub name: &'static str, pub also: &'static [&'static str], pub about: &'static str, pub inside: bool, pub theirs: bool }
/// Those that take something after their name. With any other that's a message like all others: `/help 是做什么的`.
pub const TAKES: [&str; 9] = ["new", "sessions", "rename", "compact", "context", "loop", "model", "effort", "preset"];
const fn here(name: &'static str, also: &'static [&'static str], about: &'static str) -> Own { Own { name, also, about, inside: false, theirs: false } }
const fn inside(name: &'static str, also: &'static [&'static str], about: &'static str) -> Own { Own { name, also, about, inside: true, theirs: false } }
pub const OWN: [Own; 22] = [
    here("new", &[], zh!("新建会话")), here("sessions", &["resume"], zh!("切换会话")), inside("rename", &[], zh!("重命名会话")), inside("delete", &[], zh!("删除当前会话")),
    inside("undo", &["rewind"], zh!("撤回最近发送的消息")), inside("redo", &[], zh!("从最近发送的消息重新运行")), inside("edit", &[], zh!("编辑最近发送的消息并重新发送")), inside("jump", &[], zh!("跳转到发送过的消息")),
    Own { theirs: true, ..inside("clear", &["reset"], zh!("清空上下文")) }, Own { theirs: true, ..inside("compact", &[], zh!("压缩上下文")) }, inside("context", &[], zh!("查看或设置上下文窗口")), Own { theirs: true, ..here("loop", &[], zh!("循环执行")) },
    inside("stop", &[], zh!("停止当前会话的所有任务")), here("model", &[], zh!("切换模型")), here("effort", &[], zh!("调整思考强度")), here("preset", &[], zh!("切换预设")), here("config", &["settings"], zh!("打开配置")),
    inside("status", &[], zh!("查看会话状态")), inside("copy", &[], zh!("复制最近的回答")), inside("export", &[], zh!("导出当前会话")), here("help", &[], zh!("查看按键和命令")), here("exit", &["quit"], zh!("退出")),
];
pub fn known(name: &str) -> Option<&'static Own> { OWN.iter().find(|c| c.name == name || c.also.contains(&name)) }
/// Those that begin like this. `theirs` is what mi says it can do.
pub fn slash(theirs: &[(String, String)], begun: &str, home: bool) -> Vec<Row> {
    let begun = begun.trim_start_matches('/');
    let one = |c: &str, about: &str, cmd: Cmd| Row::Do(Entry { label: format!("/{c}"), sign: None, key: about.into(), tick: None, bad: false, off: false, cmd });
    let own = OWN.iter().filter(|c| (c.name.starts_with(begun) || c.also.iter().any(|a| !begun.is_empty() && a.starts_with(begun))) && !(home && c.inside) && (!c.theirs || theirs.iter().any(|t| t.0 == c.name)));
    let more = theirs.iter().filter(|(c, _)| c.starts_with(begun) && known(c).is_none());
    own.map(|c| one(c.name, tr(c.about), if c.name == "loop" { Cmd::Slash("/loop ".into()) } else { Cmd::Own(c.name) })).chain(more.map(|(c, about)| one(c, about, Cmd::Slash(format!("/{c} "))))).collect()
}
/// What can be done with a picture.
pub fn shot(p: &Path, large: bool) -> Vec<Row> {
    let of = || p.to_path_buf();
    let mut v = vec![];
    if !large { v.push(entry(tr("查看大图"), Sign::Pic, Cmd::Large(of()))); }
    v.extend([entry(tr("复制图片"), Sign::Copy, Cmd::CopyPicture(of())), entry(tr("另存为…"), Sign::File, Cmd::SavePicture(of())), entry(tr("用默认程序打开"), Sign::Out, Cmd::Outside(of()))]);
    // Where it is means nothing if it's only there because we needed it to be somewhere.
    if !crate::pics::is_ours(p) && let Some(d) = p.parent() { v.extend([Row::Line, entry(tr("打开所在目录"), Sign::Dir, Cmd::Show(d.to_string_lossy().into_owned()))]); }
    v
}
/// What can be done with a file that's named somewhere.
pub fn file(p: &Path) -> Vec<Row> {
    let mut v = vec![entry(tr("用默认程序打开"), Sign::Out, Cmd::Outside(p.into()))];
    if let Some(d) = p.parent() { v.push(entry(tr("打开所在目录"), Sign::Dir, Cmd::Show(d.to_string_lossy().into_owned()))); }
    v.push(entry(tr("复制路径"), Sign::Copy, Cmd::CopyDir(p.to_string_lossy().into_owned())));
    v
}
pub fn link(u: &str) -> Vec<Row> {
    let mut v = vec![];
    if crate::flow::is_net(u) { v.push(entry(tr("打开链接"), Sign::Web, Cmd::Link(u.into()))); } else if crate::paths::scheme(u).is_none() { v.push(entry(tr("打开"), Sign::File, Cmd::Follow(u.into()))); }
    v.push(entry(tr("复制地址"), Sign::Copy, Cmd::CopyDir(u.into())));
    v
}
/// What can be done about a line of a file.
pub fn line(p: std::path::PathBuf, n: u32) -> Vec<Row> { vec![Row::Line, with(entry(tr("在编辑器中打开这一行"), Sign::Pen, Cmd::Edit(p, n)), |e| e.key = tr!("第 {} 行", n))] }
/// What there is to know about a session, and what it has used.
pub fn status(s: &Session) -> Vec<Row> {
    let pair = |a: &str, b: String| Row::Pair(a.into(), b);
    let name = |c: &Choice| c.all.iter().find(|o| o.0 == c.now).map_or_else(|| c.now.clone(), |o| o.1.clone());
    let mut v = vec![pair(tr("会话 ID"), s.id.clone()), pair(tr("当前工作目录"), short(&s.dir)), pair(tr("预设"), s.preset.1.clone()), pair(tr("模型"), name(&s.model)), Row::Line];
    v.extend(usage(s));
    v
}
pub fn words(sel: bool, field: bool) -> Vec<Row> { let mut v = vec![with(entry(tr("复制"), Sign::Copy, Cmd::Copy), |e| { e.off = !sel; e.key = "Ctrl+C".into(); })]; if field { v.push(with(entry(tr("粘贴"), Sign::File, Cmd::Paste), |e| e.key = "Ctrl+V".into())); } v.push(with(entry(tr("全选"), Sign::All, Cmd::All(field)), |e| e.key = "Ctrl+A".into())); v }

/// How much of something is left that's so near to an end.
/// A row that's there as a whole is as clear as the others.
fn near(d: f32, k: f32) -> f32 { ((d / k - 3.0) / 9.0).clamp(0.0, 1.0) }
const LONG: f32 = 26.0;
/// What's cut off at an end of the list fades away towards it. `r` is where the list is, in pixels, and `more` whether there's more above and below.
pub fn fade(v: &mut [qingqi::paint::Quad], r: [f32; 4], more: (bool, bool), k: f32) {
    let long = LONG * k;
    // What's behind several rows stays: it would go as a whole, by where its middle is.
    for q in v.iter_mut().filter(|q| q.rect[3] < 3.0 * long && q.clip[1] >= r[1] - 0.5 && q.clip[3] <= r[1] + r[3] + 0.5) {
        let y = q.rect[1] + q.rect[3] / 2.0;
        let shown = if more.0 { near(y - r[1], k) } else { 1.0 } * if more.1 { near(r[1] + r[3] - y, k) } else { 1.0 };
        q.color[3] = (q.color[3] as f32 * shown) as u8;
    }
}

/// Names of models that are longer than this has room for are cut in the middle.
const MODELS: f32 = 316.0;
pub const EDGE: f32 = 6.0;
/// What the list of commands is found by. It's in the window itself: a surface of its own can't change its size at once.
pub const SLASH: &str = "slash";
/// The number of a menu beside another is as much more than that one's.
const UNDER: u64 = 1 << 32;
/// What's between it and the one it's beside, or the end of the screen. That's a part of it, on whichever side it is, so that the pointer gets there.
pub const APART: f32 = 4.0;
fn beside(f: &Foot) -> Vec<Row> { f.1.iter().map(|(s, on, c)| tick(s, *on, c.clone())).collect() }
impl Menu {
    pub fn new(id: u64, from: From, at: [f32; 4], side: Side, rows: Vec<Row>) -> Menu { Menu { id, from, at, side, rows, text: None, at_row: None, find: None, plain: false, foot: None, sub: None, under: false, also: vec![], list: 0, most: 508.0, rolls: false, goes: false, least: 0.0, size: None, scroll: Scroll::default(), wanted: false } }
    /// What's looked for, if that can be done.
    fn sought(&self) -> &str { self.find.as_ref().map_or("", |f| &f.text) }
    /// The next one in this direction that can be chosen, around the ends.
    pub fn step(&mut self, by: isize) {
        let n = (self.rows.len() + self.foot.is_some() as usize) as isize;
        // From the one that's chosen already, if there is one.
        let now = || self.rows.iter().position(|r| matches!(r, Row::Do(e) if e.tick == Some(true))).filter(|_| self.sought().is_empty());
        let from = self.at_row.or_else(now).map_or(if by > 0 { -1 } else { n }, |i| i as isize);
        if let Some(i) = (1..=n).map(|k| (from + by * k).rem_euclid(n) as usize).find(|i| self.rows.get(*i).is_none_or(|r| matches!(r, Row::Do(e) if !e.off))) { self.at_row = Some(i); if i < self.rows.len() { (self.wanted, self.rolls) = (true, true); } }
    }
    /// Something else is looked for. The list for that is there at once, from its beginning, with the first one chosen if that's wanted.
    pub fn turn(&mut self, first: bool) {
        (self.at_row, self.list, self.wanted) = (None, self.list.wrapping_add(1), true);
        if first { self.step(1); }
        self.rolls = false;
        self.scroll.to(0.0);
    }
    pub fn cmd(&self, i: usize) -> Option<Cmd> { match self.rows.get(i)? { Row::Do(e) if !e.off => Some(e.cmd.clone()), _ => None } }
    /// Where the line is that opens the menu beside it, counted like the rows.
    pub fn foot_at(&self) -> Option<usize> { self.foot.as_ref().map(|_| self.rows.len()) }
    /// Opens the menu beside it. With the keys, the one that's chosen in there is where they go on.
    pub fn open(&mut self, keys: bool, most: f32) {
        let Some(f) = &self.foot else { return };
        let s = self.sub.get_or_insert_with(|| { let mut m = Menu::new(self.id + UNDER, From::Place, [0.0; 4], Side::Beside, beside(f)); (m.under, m.most) = (true, most); Box::new(m) });
        if keys { s.at_row = None; s.step(1); if let Some(i) = f.1.iter().position(|v| v.1) { s.at_row = Some(i); } self.at_row = Some(self.rows.len()); }
    }
    /// To its first line, or its last.
    pub fn end(&mut self, last: bool) { self.at_row = None; if last { self.at_row = Some(self.rows.len()); self.step(-1); } else { self.at_row = Some(self.rows.len().saturating_sub(1)); self.step(1); } }
    /// Closes it. The keys are where it was opened from.
    pub fn shut(&mut self) -> bool { let was = self.sub.take().is_some_and(|s| s.at_row.is_some()); if was { self.at_row = self.foot_at(); } was }
    /// What a line of it is known by.
    pub fn key(&self, i: usize) -> String { format!("{}-{i}", if self.under { "under" } else { "entry" }) }
    fn high(&self, l: &Look) -> f32 { self.rows.iter().map(|r| row_high(r, l)).sum::<f32>() + EDGE * 2.0 }
    fn head(&self, l: &Look) -> f32 { if self.find.is_some() { l.h36 + EDGE } else { 0.0 } }
    fn tail(&self, l: &Look) -> f32 { if self.foot.is_some() { 1.0 + EDGE * 2.0 + l.h32 } else { 0.0 } }
    pub fn has_models(&self) -> bool { self.rows.iter().any(|r| matches!(r, Row::Do(Entry { cmd: Cmd::Model(_), .. }))) }
    /// What's in it from now on. True if that's something else. It stays as large as it is.
    pub fn renew(&mut self, rows: Vec<Row>, foot: Option<Foot>) -> bool {
        if self.rows == rows && self.foot == foot { return false; }
        // There may be others to choose from now, or none.
        match &foot { None => self.sub = None, Some(f) => if let Some(s) = &mut self.sub { let v = beside(f); if v.len() != s.rows.len() { s.forget(); s.at_row = None; } s.rows = v; } }
        (self.rows, self.foot) = (rows, foot);
        true
    }
    pub fn is_measured(&self) -> bool { self.size.is_some() }
    /// Has it measured again.
    pub fn forget(&mut self) { self.size = None; if let Some(s) = &mut self.sub { s.size = None; } }
    /// How large it is, in a window this high.
    pub fn measure(&mut self, p: &mut Painter, k: f32, l: &Look, window: f32) {
        let wide = |p: &mut Painter, s: &str, size: f32| p.line(s, Style { size: (size * k * 64.0) as i32, bold: false, mono: false }).width / k;
        let foot = self.foot.as_ref().map(|(name, v)| wide(p, name, l.t3) + v.iter().map(|v| wide(p, &v.0, l.t4)).fold(0.0, f32::max) + 24.0 + 24.0 + 20.0);
        let w = self.rows.iter().chain(&self.also).map(|r| match r {
            Row::Do(e) => wide(p, &e.label, l.t3) + if e.key.is_empty() { 0.0 } else { 24.0 + wide(p, &e.key, l.t4) } + if e.sign.is_some() { 26.0 } else { 0.0 } + if e.tick.is_some() { 26.0 } else { 0.0 } + 20.0,
            Row::Head(s) => wide(p, s, l.t4) + 20.0,
            Row::Pair(a, b) => wide(p, a, l.t3) + wide(p, b, l.t3) + 20.0 + 32.0,
            Row::Words(s, _) => s.lines().map(|s| wide(p, s, l.t3)).fold(0.0, f32::max).min(360.0) + 20.0,
            _ => 0.0,
        }).chain(foot).fold(self.least, f32::max).ceil() + EDGE * 2.0;
        let w = self.size.map_or(w.clamp(if self.under { 120.0 } else { 180.0 }, if self.has_models() { MODELS } else { 420.0 }), |s| s.0);
        for r in &mut self.rows { if let Row::Words(s, n) = r {
            let a = self.text.get_or_insert_default();
            // From its beginning.
            if a.text() != s { a.set(s); a.edit.set_selection(0, 0); }
            // No more of it at once than leaves the rest in sight, in half of the window.
            let most = ((window / 2.0 - 180.0) / (l.t3 * 1.5)).floor().clamp(3.0, LINES);
            let all = (a.fit(p, k, w - EDGE * 2.0 - 20.0, Set { size: l.t3, line: l.t3 * 1.5 }) / (l.t3 * 1.5)).round().max(1.0);
            // Half a line more says that it goes on.
            *n = if all > most { most + 0.5 } else { all };
        } }
        if self.size.is_some() { return; }
        // Another model may have something below, and there's to be room for it.
        let foot = if self.has_models() { 1.0 + EDGE * 2.0 + l.h32 } else { self.tail(l) };
        let (all, more) = (self.high(l), self.head(l) + foot);
        // It doesn't cover what it came from, if there's room for that at all.
        let room = if matches!(self.from, From::Button(_)) { (self.at[1]).max(window - self.at[1] - self.at[3]) - 8.0 } else { window - 40.0 };
        let h = all.min(self.most).min((room.min(window - 40.0) - more).max(120.0));
        // It ends between two rows, rather than within one.
        let h = if h < all { self.rows.iter().scan(EDGE, |y, r| { *y += row_high(r, l); Some(*y) }).take_while(|y| *y <= h).last().filter(|y| *y > 100.0).unwrap_or(h) } else { h };
        self.size = Some((w, h + more));
        self.scroll.fit(h, all);
        (self.wanted, self.rolls) = (true, false);
    }
    /// Paints the text into its place, once that's known.
    pub fn read(&mut self, p: &mut Painter, k: f32, e: &El, t: &Tone) {
        let (Some(a), Some(r)) = (&mut self.text, e.find(&|e| e.key == WORDS).map(|e| e.rect)) else { return };
        let from = p.quads.len();
        a.paint(p, r, &Ink { text: t.ink, hint: t.faint, select: t.select }, "");
        // A line is as light as there's of it in sight, all of it alike.
        let (at, line) = (a.scroll.at, r[3] / self.rows.iter().find_map(|r| if let Row::Words(_, n) = r { Some(*n) } else { None }).unwrap_or(1.0));
        for q in &mut p.quads[from..] {
            let top = (((q.rect[1] + q.rect[3] / 2.0) / k - r[1] + at) / line).floor() * line - at;
            q.color[3] = (q.color[3] as f32 * (((top + line).min(r[3]) - top.max(0.0)) / line + 0.02).clamp(0.0, 1.0)) as u8;
        }
    }
    /// What the keys do to the text in it, and what's to be copied then. None if they're for something else.
    pub fn reads(&mut self, key: &Key) -> Option<String> {
        let a = self.text.as_mut()?;
        let (at, most, page) = (a.scroll.at, a.scroll.most(), (a.scroll.view - 20.0).max(20.0));
        let to = match key {
            Key::Command('c') => return Some(a.edit.selected().to_owned()),
            Key::Command('a') => { a.edit.set_selection(0, usize::MAX); at }
            // The lines below are chosen once there's no more of it.
            Key::Down if self.at_row.is_none() && at < most - 0.5 => at + 60.0,
            Key::Up if at > 0.5 => { self.at_row = None; at - 60.0 }
            Key::Up | Key::Down => return None,
            _ if most <= 0.5 => return None,
            Key::PageDown => at + page, Key::PageUp => at - page,
            Key::Home => at - 2.0 * most, Key::End => at + 2.0 * most,
            _ => return None,
        };
        let by = to - at;
        if by.abs() > 0.5 { if qingqi::design::motion() { a.scroll.wheel(by / 6.0, true, false) } else { a.scroll.to(at + by) } }
        Some(String::new())
    }
    /// Whether there's more of the rows above and below what's in sight.
    pub fn more(&self) -> (bool, bool) { (self.scroll.at > 0.5, self.scroll.at < self.scroll.most() - 0.5) }
    pub fn view(&mut self, k: f32, l: &Look, t: &Tone, signs: &Signs, h: f32) -> El {
        let all = self.high(l);
        let (head, tail) = (self.head(l), self.tail(l));
        let h = h - tail;
        self.scroll.fit(h - head, all);
        if std::mem::take(&mut self.wanted) && let Some(i) = self.at_row.filter(|i| *i < self.rows.len()).or(self.rows.iter().position(|r| matches!(r, Row::Do(e) if e.tick == Some(true)))) { let y: f32 = self.rows[..i].iter().map(|r| row_high(r, l)).sum::<f32>() + EDGE; let was = self.scroll.at; self.scroll.show(y, l.h32, 30.0);
            let by = self.scroll.at - was;
            if std::mem::take(&mut self.rolls) && qingqi::design::motion() && by.abs() > 0.5 { self.scroll.to(was); self.scroll.wheel(by / 6.0, true, false); self.goes = true; } }
        let pic = |s: Sign, size: f32, c: Color| qingqi::el::picture(Some(signs.get(s, (size * k).round() as u32)), size, c);
        let say = |s: &str, size: f32, c: Color| text(s, size, c).cut(Cut::End);
        let mut e = col().key(if self.from == From::Words { SLASH } else { "menu" }).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(28.0)).on_press(Do::Nothing);
        if let Some(f) = &self.find {
            e = e.child(row().h(head).w_full().px(EDGE).pt(EDGE).child(row().w_full().h(l.h36).radius(l.r10).fill(t.used).px(10.0).gap(8.0).center_y().key("menu-seek").on_press(Do::Seek).child(pic(Sign::Find, 14.0, t.dim)).child(el::field(f, if self.from == From::Button("branch".into()) { tr("搜索或新建分支") } else if self.from == From::Button("git-onto".into()) { tr("搜索分支") } else if self.plain { tr("搜索") } else { tr("搜索模型") }, l.t3, t.ink, t.faint, t.select).key("menu-find").w_full())));
        }
        let over = self.scroll.most() > 0.5;
        // One in the window itself may be on a surface of its own, where nothing gets at it any more once it's drawn: so its rows know by themselves how near to an end they are.
        let (more, at, mut end) = (if self.from == From::Words { self.more() } else { (false, false) }, self.scroll.at, EDGE);
        let mut clear = |r: &Row| { let y = end + row_high(r, l) / 2.0 - at; end += row_high(r, l); (if more.0 { near(y, 1.0) } else { 1.0 }) * if more.1 { near(h - head - y, 1.0) } else { 1.0 } };
        let mut e = e.child(col().key("menu-rows").w_full().h(h - head).px(EDGE).py(EDGE).scroll(if over { self.scroll.at } else { 0.0 }).child(crate::bend::mark(&format!("rows{}", self.list), self.at_row.map(|i| self.key(i)).as_deref(), l.r10, t.over)).children(self.rows.iter().enumerate().map(|(i, r)| (match r {
            Row::Line => col().h(9.0).w_full().px(10.0).pt(4.0).child(el::el().h(1.0).w_full().fill(t.line)),
            Row::Head(s) => row().h(28.0).w_full().px(10.0).pt(4.0).center_y().child(say(s, l.t4, t.dim)),
            Row::Pair(a, b) => row().h(28.0).w_full().px(10.0).gap(12.0).center_y().child(say(a, l.t3, t.dim).grow(1.0)).child(text(b.as_str(), l.t3, t.ink)),
            Row::Words(s, _) => col().h(row_high(r, l)).w_full().px(10.0).py(2.0).child(col().key(WORDS).label(s.as_str()).w_full().grow(1.0).on_press(Do::Read)),
            Row::Meter(v, high) => col().h(18.0).w_full().px(10.0).pt(5.0).child(row().h(5.0).w_full().radius(2.5).fill(t.soft).child(el::el().h(5.0).w_full().grow(v.clamp(0.0, 1.0)).radius(2.5).fill(if *high { t.warn } else { t.dim })).child(el::el().h(5.0).grow(1.0 - v.clamp(0.0, 1.0)))),
            Row::Do(e) => {
                let c = if e.off { [t.faint[0], t.faint[1], t.faint[2], t.faint[3] / 2] } else if e.bad { t.bad } else { t.ink };
                let mut o = row().h(l.h32).w_full().px(10.0).gap(10.0).center_y().radius(l.r10);
                if !e.off { o = o.key(self.key(i)).label(e.label.as_str()).hover(t.over).on_press(if self.under { Do::Under(i) } else { Do::Entry(i) }); }
                if let Some(s) = e.sign { o = o.child(pic(s, 16.0, c)); }
                o = o.child(text(e.label.as_str(), l.t3, c).cut(if matches!(e.cmd, Cmd::Model(_)) { Cut::Middle } else { Cut::End }).grow(1.0));
                if !e.key.is_empty() { o = o.child(text(e.key.as_str(), l.t4, t.dim)); }
                if let Some(on) = e.tick { o = o.child(if on { pic(Sign::Tick, 16.0, t.accent) } else { el::el().size(16.0, 16.0) }); }
                o
            }
        }).shown(clear(r)))));
        if let Some((name, v)) = &self.foot {
            let i = self.rows.len();
            let now = v.iter().find(|v| v.1).map_or("", |v| &v.0);
            let on = self.at_row == Some(i) || self.sub.is_some();
            let o = row().key(self.key(i)).label(*name).w_full().h(l.h32).px(10.0).gap(8.0).center_y().radius(l.r10).fill(if on { t.over } else { [0; 4] }).hover(if on { [0; 4] } else { t.over }).on_press(Do::Entry(i))
                .child(text(*name, l.t3, t.ink).cut(Cut::End).grow(1.0)).child(text(now, l.t4, t.dim)).child(pic(Sign::Right, 14.0, t.dim));
            e = e.child(col().w_full().h(tail).child(el::el().h(1.0).w_full().fill(t.line)).child(col().w_full().padding(EDGE).child(o)));
        }
        e
    }
}
/// So much of a text is in sight at once.
const LINES: f32 = 8.0;
/// What the text is found by.
pub const WORDS: &str = "menu-text";
fn row_high(r: &Row, l: &Look) -> f32 { match r { Row::Do(_) => l.h32, Row::Head(_) | Row::Pair(..) => 28.0, Row::Line => 9.0, Row::Meter(..) => 18.0, Row::Words(_, n) => n.max(1.0) * l.t3 * 1.5 + 4.0 } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_cannot_be_chosen_is_passed_over() {
        let mut s = Session::default(); s.id = "a".into();
        let mut rows = session(&s, &Keep::default());
        if let Row::Do(e) = &mut rows[1] { e.off = true; }
        let mut m = Menu::new(1, From::Place, [0.0; 4], Side::Below, rows);
        let mut v = vec![];
        for _ in 0..4 { m.step(1); v.push(m.at_row.unwrap()); }
        m.step(-1);
        assert_eq!((v, m.at_row, m.cmd(1), m.cmd(3), m.cmd(9)), (vec![0, 2, 4, 0], Some(4), None, None, None));
    }
    #[test]
    fn a_branch_at_a_remote_can_be_come_after() {
        let v = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let mut g = Git::new(None);
        g.found = Some(Found::Repo(std::sync::Arc::new(crate::git::Repo { branch: "work".into(), upstream: Some("origin/work".into()), branches: v(&["work", "main"]), far: v(&["origin/main", "origin/work", "origin/new"]), ..Default::default() })));
        let kind = |v: Vec<Row>| v.iter().map(|r| match r { Row::Do(e) => e.label.clone(), Row::Head(s) => format!("[{s}]"), _ => "-".into() }).collect::<Vec<_>>().join(" ");
        assert_eq!(kind(onto(&g, "")), "main [远程仓库] origin/work origin/main origin/new");
        // To go to one that's here already the one here is meant.
        assert_eq!(kind(branches(&g, "")), "work main [仅在远程仓库] origin/new");
    }
    #[test]
    fn models_are_grouped_and_found() {
        let m = Choice { now: "@lite".into(), all: [("@flagship", "@旗舰", "乙/claude-opus-5-5"), ("@lite", "@轻量", "甲/x"), ("a/x", "x", "甲"), ("b/y", "y", "乙"), ("b/claude-opus-5-5", "claude-opus-5-5", "乙")].map(|(a, b, c)| (a.into(), b.into(), c.into())).into() };
        let kind = |v: Vec<Row>| v.iter().map(|r| match r { Row::Do(e) => if e.key.is_empty() { e.label.clone() } else { format!("{}={}", e.label, e.key) }, Row::Head(s) => format!("[{s}]"), _ => "-".into() }).collect::<Vec<_>>().join(" ");
        assert_eq!(kind(models(&m, "")), "@旗舰=claude-opus-5-5 @轻量=x [甲] x [乙] y claude-opus-5-5");
        assert_eq!((kind(models(&m, "Opus 5.5")), kind(models(&m, "旗舰")), kind(models(&m, "q"))), ("@旗舰=claude-opus-5-5 [乙] claude-opus-5-5".into(), "@旗舰=claude-opus-5-5".into(), "[无匹配的模型]".into()));
    }
    #[test]
    fn commands_are_those_of_the_terminal() {
        let theirs: Vec<(String, String)> = [("compact", "a"), ("clear", "b"), ("loop", "c"), ("review", "看看")].map(|(a, b)| (a.into(), b.into())).into();
        let v = |b: &str, home: bool| slash(&theirs, b, home).iter().map(|r| match r { Row::Do(e) => e.label.clone(), _ => String::new() }).collect::<Vec<_>>().join(" ");
        assert_eq!((v("/re", false), v("/c", false), v("/q", true), v("/x", false)), ("/sessions /rename /undo /redo /clear /review".into(), "/clear /compact /context /config /copy".into(), "/exit".into(), String::new()));
        assert_eq!(v("/", true), "/new /sessions /loop /model /effort /preset /config /help /exit /review");
        assert_eq!((v("/", false).split(' ').count(), known("quit").map(|c| c.name), known("review").is_none()), (23, Some("exit"), true));
    }
    #[test]
    fn a_title_can_be_given_at_any_time() {
        let mut s = Session::default();
        s.busy = Some(std::time::Instant::now());
        assert!(session(&s, &Keep::default()).iter().all(|r| !matches!(r, Row::Do(e) if e.off)));
    }
    #[test]
    fn what_is_below_opens_beside_it() {
        let e = |now: &str, v: &[&str]| Choice { now: now.into(), all: v.iter().map(|v| ((*v).into(), (*v).into(), String::new())).collect() };
        let two = Choice { now: "a/x".into(), all: [("a/x", "x", "a"), ("a/y", "y", "a")].map(|(a, b, c)| (a.into(), b.into(), c.into())).into() };
        let mut m = Menu::new(1, From::Place, [0.0; 4], Side::Below, models(&two, ""));
        m.foot = efforts(&e("low", &["default", "low", "high"]));
        // The keys get to it below the last model, and from there to the first again.
        for _ in 0..2 { m.step(1); }
        assert_eq!((m.at_row, m.foot_at(), m.cmd(3)), (Some(3), Some(3), None));
        m.step(1); assert_eq!(m.at_row, Some(1)); m.step(-1);
        m.open(true, 300.0);
        let s = m.sub.as_mut().unwrap();
        assert_eq!((s.id != 1, s.at_row, s.cmd(2), s.key(2), s.rows.len()), (true, Some(1), Some(Cmd::Effort("high".into())), "under-2".into(), 3));
        // Another model has others, and one may have none.
        assert!(m.renew(models(&two, ""), efforts(&e("a", &["a", "b", "c", "d"]))));
        assert_eq!(m.sub.as_ref().map(|s| (s.rows.len(), s.at_row)), Some((4, None)));
        assert!(m.renew(models(&two, ""), None) && m.sub.is_none() && m.foot_at().is_none());
        m.foot = efforts(&e("a", &["a"]));
        m.open(false, 300.0);
        assert!(!m.shut() && m.sub.is_none());
        m.open(true, 300.0); m.at_row = None;
        assert!(m.shut() && m.at_row == Some(3));
        assert_eq!(efforts(&Choice::default()), None);
    }
}
