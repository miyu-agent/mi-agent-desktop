//! What the window for settings knows and asks for: this program's own settings, and those of LiteMiyu as its interface tells of them. It knows nothing of windows, and is let go of with its own.

use std::collections::HashMap;
use std::time::Instant;

use qingqi::area::Area;
use qingqi::edit::TextEdit;
use qingqi::scroll::Scroll;
use serde_json::{Value, json};

use crate::acp::Fault;
use crate::signs::Sign;
use crate::words::{tr, zh};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Topic { Common, Look, Models, Prompt, Presets, Tools, Skills, /** What only this program has. */ Desk }
/// In the order that LiteMiyu's own program for its settings has them.
pub const TOPICS: [(Topic, Sign, &str); 8] = [(Topic::Common, Sign::Gear, zh!("通用")), (Topic::Look, Sign::Sun, zh!("外观")), (Topic::Models, Sign::Chip, zh!("供应商和模型")), (Topic::Prompt, Sign::Pen, zh!("提示词")), (Topic::Presets, Sign::Set, zh!("预设")), (Topic::Tools, Sign::Term, zh!("工具")), (Topic::Skills, Sign::Bulb, zh!("技能")), (Topic::Desk, Sign::Web, zh!("浏览器和 Git"))];
/// What the page about models is divided into.
pub const TABS: [&str; 3] = [zh!("供应商"), zh!("默认模型"), zh!("模型分级")];
/// With no more than so many of them, tools and skills have no page of their own, and are on the first one.
pub const LONE: usize = 2;
/// What's looked at on a page instead of the page itself.
#[derive(Clone, PartialEq, Debug)]
pub enum Sub { Provider(String), /** Of this provider. */ Model(String, String), AddModel(String), /** Where to choose one that's to be added. */ Vendors, /** The one of the list that's to be added, by its number and name, or one that isn't in it. */ Vendor(Option<(String, String)>), Preset(String), AddPreset }

/// One thing of a provider, a model or a preset.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Of { Id, Name, Url, Api, /** Where the key comes from. */ Auth, Key, Env, Window, Output, Inputs, Effort, Heat, /** What a preset begins with. */ Base }
/// With more than so many models, a list can be looked through.
pub const FEW: usize = 8;
/// Whatever can be set, or written in.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum At { /** Of this program, by its name in the file. */ Own(&'static str), /** Of this program too, and kept with what it remembers. */ Git(&'static str), /** Of LiteMiyu, by its key. */ Lite(String), /** What that is counted in. */ Unit(String), Chat, Sight, /** The model of a tier. */ Tier(usize), Provider(String, Of), Model(String, String, Of), Prompt, /** What this preset is called. */ Preset(String), /** Whether it has this. */ Has(String, String), Skill(String), Tool(String), /** Of what's to be added. */ New(Of), /** What's looked for in all settings, and in the list on this page. */ All, Here, /** Which page that is, where there's no room for all of them, and which part of it. */ Page, Tab }
impl At { /** What it's called in the window. */ pub fn key(&self) -> String { format!("at-{self:?}") } }

/// What a press does.
#[derive(Clone, PartialEq, Debug)]
pub enum Press { /** Opens the window. */ Begin(Topic), Turn(Topic), Open(Sub), /** The same, in place of what was looked at. */ Show(Sub), /** A new preset that begins like this one. */ Copy(String), Back, /** Writes in it. */ Field(At), Save(At), /** What was written there is forgotten. */ Leave(At), Put(At, Value), /** It's as if nobody had set it. */ Usual(At), /** One of several that are beside each other. The keys do something with it, and presses don't. */ Several(At), /** One of a list. */ Pick(At), Add, /** This provider is asked, or one of its models. */ Test(String, Option<String>), Refresh(String), Remove(Gone), Sure, Unsure, /** Everything in this preset, or nothing. */ Every(String), Again(List), Vendors, /** The file with this program's settings, or LiteMiyu's. */ File(bool) }
/// What's to be deleted.
#[derive(Clone, PartialEq, Debug)]
pub enum Gone { Provider(String), Model(String, String), Preset(String) }
/// What has to be answered first: what's asked, what there is to know about it, the button, and what's done then.
#[derive(Clone, PartialEq, Debug)]
pub struct Sure { pub title: String, pub about: String, pub yes: String, pub bad: bool, pub then: Then }
#[derive(Clone, PartialEq, Debug)]
pub enum Then { Gone(Gone), /** Text that somebody has written is as it was at first. */ Usual(At), /** The window closes, and what hasn't been saved goes with it. */ Close }

/// What's read from LiteMiyu as a whole.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum List { Lite, Providers, Catalog, Presets, Tree(String), Prompt, Skills, Tools }
/// What was asked, so that what comes of it can be shown there.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask { List(List), Put(At), Add, Refresh(String), Test(String, Option<String>), Remove(Gone), /** How LiteMiyu asks whether a preset may go. */ May(String), Every(String) }

/// What one of them can be: on or off, one of these, a whole number of something, or whatever else is found where it's shown.
pub enum Can { Switch, One(&'static [(&'static str, &'static str)]), Count(&'static str), Browser, Search }
/// One of this program's own: where it is, what it's called in the file and here, and what it's for.
pub struct Own { pub page: Topic, pub group: &'static str, pub name: &'static str, pub label: &'static str, pub help: &'static str, pub can: Can }
const fn own(page: Topic, group: &'static str, name: &'static str, label: &'static str, help: &'static str, can: Can) -> Own { Own { page, group, name, label, help, can } }
/// How much of the ground of menus there is, by its name in the file that's for how all of qingqi looks.
pub const GROUND: &str = "menu-background-opacity";
/// The one that LiteMiyu has as well. Both are set together.
pub const TONGUE: &str = "ui.language";
const VIEW: &str = zh!("显示");
const LINE: &str = zh!("时间线");
pub const OWN: [Own; 16] = [
    own(Topic::Common, "", "language", zh!("界面语言"), "", Can::One(&[("system", zh!("跟随系统")), ("zh", "中文"), ("en", "English")])),
    own(Topic::Common, "", "stop-at-start", zh!("停在回答开头"), zh!("回答超过一屏时停在开头，关闭时一直跟到最后一行"), Can::Switch),
    own(Topic::Common, "", "link-titles", zh!("链接显示网页标题"), zh!("自动打开回答末尾的链接，取标题和图标，关闭时只写网站的名称"), Can::Switch),
    own(Topic::Common, "", "notify", zh!("完成时发通知"), zh!("回答完成或出错时，如果窗口没有焦点，就发桌面通知"), Can::Switch),
    own(Topic::Look, VIEW, "colors", zh!("明暗"), "", Can::One(&[("system", zh!("跟随系统")), ("dark", zh!("深色")), ("light", zh!("浅色"))])),
    own(Topic::Look, VIEW, "text-size", zh!("字号"), "", Can::One(&[("13", zh!("小")), ("14", zh!("默认")), ("15", zh!("大")), ("17", zh!("特大"))])),
    own(Topic::Look, VIEW, "motion", zh!("动画"), "", Can::One(&[("0", zh!("关")), ("0.6", zh!("快")), ("1", zh!("默认"))])),
    own(Topic::Look, VIEW, GROUND, zh!("菜单背景"), zh!("磨砂会隐约透出后面的内容，桌面不支持时仍是实色"), Can::One(&[("", zh!("跟随系统")), ("0.6", zh!("磨砂")), ("1", zh!("实色"))])),
    own(Topic::Look, LINE, "fold-steps", zh!("自动折叠时间线"), zh!("回答开始以后，把步骤折叠为一行概要，关闭时一直展开"), Can::Switch),
    own(Topic::Look, LINE, "expand-thoughts", zh!("自动展开思考内容"), zh!("直接显示思考的全文，关闭时只显示最后几行"), Can::Switch),
    own(Topic::Look, LINE, "thinking-lines", zh!("思考预览行数"), zh!("最多显示思考的最后几行，0 为不显示"), Can::Count(zh!("行"))),
    own(Topic::Look, LINE, "command-lines", zh!("命令预览行数"), zh!("一条命令最多显示开头的几行，0 为不显示"), Can::Count(zh!("行"))),
    own(Topic::Look, LINE, "output-lines", zh!("输出预览行数"), zh!("命令的输出最多显示最后几行，0 为不显示"), Can::Count(zh!("行"))),
    own(Topic::Desk, zh!("浏览器"), "browser", zh!("使用的浏览器"), zh!("右栏的浏览器页用它显示网页"), Can::Browser),
    own(Topic::Desk, zh!("浏览器"), "browser-ai", zh!("允许 AI 操作"), zh!("AI 可以在浏览器页里打开网页、点击和填写，从新会话开始生效"), Can::Switch),
    own(Topic::Desk, zh!("浏览器"), "search", zh!("搜索引擎"), zh!("自动：时区是上海时用必应，其他用谷歌"), Can::Search),
];
/// Those about git, which the page for it goes by.
pub const GIT: [Own; 1] = [own(Topic::Desk, "Git", "unstaged", zh!("没有暂存时提交"), zh!("一个文件都没有暂存就按下提交时，先问你还是全部暂存再提交"), Can::One(&[("ask", zh!("先问")), ("all", zh!("全部暂存"))]))];
/// Where the address is written that's searched with, if it's none of those in the list.
pub const SEEK: &str = "search-address";
/// Where LiteMiyu's own are, by how their names begin, and how they're said here. An empty text is LiteMiyu's own. Those that aren't in this list are on the first page, as LiteMiyu has them.
pub const LITE: [(&str, Topic, &str, &str, &str); 8] = [
    ("sessions.default", Topic::Common, zh!("会话"), zh!("默认预设"), zh!("新会话使用的预设")),
    ("compaction.line", Topic::Common, zh!("会话"), zh!("压缩触发线"), zh!("上下文用到窗口的多少时自动压缩，0 为不自动压缩")),
    ("jobs.max_running", Topic::Common, zh!("会话"), zh!("后台命令最长运行时间"), zh!("到了时间就终止，并且告诉 AI，0 为不限制")),
    ("profile.", Topic::Prompt, "", "", ""),
    ("tool.block_dangerous", Topic::Tools, zh!("工具"), zh!("拦截危险命令"), zh!("不运行删除家目录、结束全部进程这类命令，只能防止失误")),
    ("tool.", Topic::Tools, zh!("工具"), "", ""),
    ("features.", Topic::Tools, zh!("工具"), "", ""),
    ("skills.", Topic::Skills, "", "", ""),
];
/// What it means to switch one of LiteMiyu's own tools or skills, where its line only names what that does.
pub fn told(of: &Value) -> Option<&'static str> {
    match (str(&of["name"]), str(&of["source"])) { ("web", "") => Some(tr("开启后 AI 可以搜索和读取网页")), ("skill-creator", "builtin") => Some(tr("教 AI 怎样新建和修改技能，关闭后 AI 不再知道这些步骤")), _ => None }
}
/// On which page one of LiteMiyu's is.
pub fn place(key: &str) -> Topic { LITE.iter().find(|l| key.starts_with(l.0)).map_or(Topic::Common, |l| l.1) }
/// So long is a time, as LiteMiyu writes it: how many, and of what.
pub fn span(s: &str) -> (&str, Option<char>) { match s.chars().last() { Some(c @ ('s' | 'm' | 'h')) => (&s[..s.len() - 1], Some(c)), _ => (s, None) } }
pub const UNITS: [(char, &str); 3] = [('s', zh!("秒")), ('m', zh!("分钟")), ('h', zh!("小时"))];

fn str(v: &Value) -> &str { v.as_str().unwrap_or_default() }
/// As it's written in a field.
pub fn said(v: &Value) -> String { match v { Value::Null => String::new(), Value::String(s) => s.clone(), Value::Array(a) => a.iter().map(said).collect::<Vec<_>>().join(","), v => v.to_string() } }

/// One number or so of a model: what it is, whether the user has set it, and what it is otherwise.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Val { pub now: Box<str>, pub own: bool, pub other: Box<str>, /** Who says that. */ pub from: Box<str> }
impl Val { fn of(v: &Value) -> Self { Val { now: said(&v["value"]).into(), own: !v["own"].is_null(), other: said(&v["inherited"]).into(), from: str(&v["sourceLabel"]).into() } } }
#[derive(Clone, PartialEq, Debug)]
pub struct Model { pub id: Box<str>, pub name: Box<str>, pub usable: bool, pub images: bool, pub custom: bool, pub efforts: Vec<Box<str>>, pub inputs: Val, pub window: Val, pub output: Val, pub effort: Val, pub heat: Val, /** It can be told how hot it's to be. */ pub heats: bool }
#[derive(Clone, PartialEq, Debug)]
pub struct Provider { pub id: String, pub name: String, pub shared: bool, pub driver: String, pub url: String, pub key: String, /** Why it can't be used, if that's so. */ pub reason: Option<String>, pub models: Vec<Model>, /** Its models couldn't be fetched just now. */ pub error: Option<String> }
impl Provider {
    fn of(v: &Value) -> Self {
        let s = |k: &str| str(&v[k]).to_owned();
        let models = v["models"].as_array().into_iter().flatten().map(|m| Model {
            id: str(&m["id"]).into(), name: str(&m["name"]).into(), usable: m["selectable"] != false, images: m["images"] == true, custom: m["custom"] == true, efforts: m["efforts"].as_array().into_iter().flatten().map(|e| str(e).into()).collect(),
            inputs: Val::of(&m["inputs"]), window: Val::of(&m["window"]), output: Val::of(&m["maxOutput"]), effort: Val::of(&m["effort"]), heat: Val::of(&m["temperature"]), heats: m["temperature"]["supported"] != false,
        }).collect();
        Provider { id: s("id"), name: s("name"), shared: v["shared"] == true, driver: s("driver"), url: s("baseUrl"), key: s("key"), reason: (v["usable"] == false).then(|| s("reason")), models, error: v["modelsError"].as_str().map(Into::into) }
    }
    pub fn model(&self, id: &str) -> Option<&Model> { self.models.iter().find(|m| &*m.id == id) }
}
/// The kinds of interface that LiteMiyu knows, as it calls them.
pub const APIS: [(&str, &str); 3] = [("openai-chat", zh!("OpenAI 兼容")), ("openai-responses", "OpenAI Responses"), ("anthropic", "Anthropic")];
/// What stands for a model that's chosen elsewhere.
pub const TIERS: [(&str, &str); 3] = [("@flagship", zh!("旗舰")), ("@normal", zh!("普通")), ("@lite", zh!("轻量"))];

#[derive(Default)]
pub struct Settings {
    pub page: Option<Topic>, /** What's looked at there, the last one on top, and how far down what's under it was. */ pub subs: Vec<(Sub, f32)>,
    /** What has the keys, by its name in the window, and where that was among the others. It's shown once a key was used. */ pub focus: String, pub nth: usize, pub ring: bool, /** It's to be brought into sight. */ pub seek: bool,
    /** What's written in. */ pub typed: Option<At>, pub edits: HashMap<At, TextEdit>, pub areas: HashMap<At, Area>, pub scroll: Scroll, /** The list beside that, if there's room for both, and which part of the page this is. */ pub side: Scroll, pub split: bool, pub tab: usize, /** Where the long list on the page begins, and how much of the page is in sight. */ pub top: f32,
    /** What LiteMiyu can do. */ pub can: Value, pub lite: Option<Value>, pub providers: Option<Vec<Provider>>, pub chat: String, pub sight: String, /** The three tiers, if LiteMiyu tells of them. */ pub tiers: Option<[String; 3]>, /** Which of the chosen models are from what's shared with other programs, by the names LiteMiyu has for them. */ shared: Vec<String>, pub catalog: Option<Value>, pub presets: Option<Value>, pub trees: HashMap<String, Value>, /** The new preset is to be like this one. */ copies: Option<(String, Value)>, pub prompt: Option<(String, bool)>, pub skills: Option<Value>, pub tools: Option<Value>,
    /** What has to be asked, and what was. */ pub wants: Vec<(Ask, &'static str, Value)>, pub asked: HashMap<u64, (Ask, Instant)>, /** What came of it: whether that's good, and what there is to say. */ pub came: Vec<(Ask, bool, String)>,
    pub sure: Option<Sure>, /** The list of a button is open. */ pub picks: Option<At>, /** What's to be added comes with a key, a variable or nothing. */ pub auth: usize, pub api: usize, pub base: usize,
    /** An address to search with is being written, though there's none yet. */ pub seeks: bool,
    /** Something was changed that new sessions go by, or the list of presets. */ pub fresh: bool, pub again: bool, /** What was in a field as it was sent. */ sent: HashMap<At, String>, /** What something is to be, until LiteMiyu has said what it is. */ hopes: HashMap<At, Value>, /** What a time is counted in, if that was chosen. */ units: HashMap<String, char>, /** This program's own that were written, for whoever has them, and those that are numbers. */ pub todo: Vec<(At, Value)>, pub own: HashMap<&'static str, String>, /** The window has closed, and this only waits until all is saved. */ pub shut: bool, /** What this program's file for the look of qingqi says of menus. */ pub ground: String,
}

impl Settings {
    pub fn new(can: Value) -> Self { Settings { can, ..Settings::default() } }
    pub fn sub(&self) -> Option<&Sub> { self.subs.last().map(|s| &s.0) }
    /// Whether this can be asked at all. If LiteMiyu's program for its settings is missing, it says so itself when it's asked, and finds it again by then.
    pub fn knows(&self, p: Topic) -> bool {
        let n = |k: &str| self.can[k].as_u64().unwrap_or(0);
        self.can["settingsError"].is_object() || match p { Topic::Common | Topic::Look | Topic::Desk => true, Topic::Prompt => n("settings") > 0, Topic::Models => n("models") > 1, Topic::Presets => n("presets") > 2, Topic::Skills => n("skills") > 0, Topic::Tools => n("tools") > 0 }
    }
    /// So few of these are there that they're on the first page.
    pub fn is_lone(&self, p: Topic) -> bool {
        let n = match p { Topic::Tools => &self.tools, Topic::Skills => &self.skills, _ => return false }.as_ref().and_then(|v| v[if p == Topic::Tools { "tools" } else { "skills" }].as_array()).map_or(0, Vec::len);
        n + self.items().filter(|i| place(str(&i["key"])) == p).count() <= LONE
    }
    /// The pages that there are.
    pub fn pages(&self) -> impl Iterator<Item = &'static (Topic, Sign, &'static str)> { TOPICS.iter().filter(|p| !self.is_lone(p.0)) }
    /// All of LiteMiyu's own that it tells of.
    pub fn items(&self) -> impl Iterator<Item = &Value> { self.lite.iter().flat_map(|l| l["items"].as_array().into_iter().flatten()).filter(|i| !str(&i["key"]).starts_with("tui.")) }
    /// The parts of the page about models. LiteMiyu may not tell of its tiers.
    pub fn tabs(&self) -> usize { if self.tiers.is_some() { 3 } else { 2 } }

    // ---------- What's asked ----------

    fn want(&mut self, a: Ask, method: &'static str, v: Value) { self.came.retain(|c| c.0 != a); self.wants.push((a, method, v)); }
    pub fn waits(&self, a: &Ask) -> Option<Instant> { self.asked.values().find(|q| q.0 == *a).map(|q| q.1) }
    pub fn came(&self, a: &Ask) -> Option<(bool, &str)> { self.came.iter().find(|c| c.0 == *a).map(|c| (c.1, c.2.as_str())) }
    /// Reads this from LiteMiyu, if it isn't there yet or is to be read again.
    pub fn read(&mut self, l: List, again: bool) {
        let a = Ask::List(l.clone());
        let there = match &l { List::Lite => self.lite.is_some(), List::Providers => self.providers.is_some(), List::Catalog => self.catalog.is_some(), List::Presets => self.presets.is_some(), List::Tree(p) => self.trees.contains_key(p), List::Prompt => self.prompt.is_some(), List::Skills => self.skills.is_some(), List::Tools => self.tools.is_some() };
        if there && !again || self.waits(&a).is_some() || self.wants.iter().any(|w| w.0 == a) || !again && self.came(&a).is_some() { return; }
        let (m, v) = match &l { List::Lite => ("_litemiyu/settings/list", json!({})), List::Providers => ("_litemiyu/providers/list", json!({})), List::Catalog => ("_litemiyu/providers/catalog", json!({"refresh": again})), List::Presets => ("_litemiyu/presets/list", json!({})), List::Tree(p) => ("_litemiyu/presets/tree", json!({"preset": p})), List::Prompt => ("_litemiyu/prompt/get", json!({})), List::Skills => ("_litemiyu/skills/list", json!({})), List::Tools => ("_litemiyu/tools/list", json!({})) };
        self.want(a, m, v);
    }
    /// What's on a page.
    pub fn read_page(&mut self, p: Topic, again: bool) {
        if !self.knows(p) { return; }
        let on = |s: &Self, k: &str| s.can[k].as_u64().is_some_and(|n| n > 0) || s.can["settingsError"].is_object();
        match p {
            Topic::Look | Topic::Desk => {}
            Topic::Common | Topic::Prompt | Topic::Tools | Topic::Skills => {
                if on(self, "settings") { self.read(List::Lite, again); if p == Topic::Prompt { self.read(List::Prompt, again); } }
                if p != Topic::Skills && p != Topic::Prompt && on(self, "tools") { self.read(List::Tools, again); }
                if p != Topic::Tools && p != Topic::Prompt && on(self, "skills") { self.read(List::Skills, again); }
            }
            Topic::Models => self.read(List::Providers, again),
            Topic::Presets => { self.read(List::Presets, again); self.read_trees(); }
        }
    }
    /// What's in every preset, so that each is there once it's looked at.
    fn read_trees(&mut self) { for p in self.preset_ids() { self.read(List::Tree(p), false); } }
    pub fn preset_ids(&self) -> Vec<String> { self.presets.as_ref().and_then(|p| p["presets"].as_array()).into_iter().flatten().map(|p| said(&p["id"])).collect() }
    /// Reads what the other pages have, once nothing else is waited for. The providers are last: with many models that takes a while.
    pub fn read_rest(&mut self) { if self.wants.is_empty() && self.asked.is_empty() { for p in [Topic::Common, Topic::Prompt, Topic::Presets, Topic::Models] { self.read_page(p, false); if !self.wants.is_empty() { return; } } } }
    /// Has LiteMiyu set this. It's shown as if that were done, and as it was again if LiteMiyu says no.
    pub fn put(&mut self, at: At, v: Value) {
        if let At::Unit(k) = &at { return self.count_in(k.clone(), said(&v)); }
        // LiteMiyu has some that are on or off in words.
        let v = if let At::Lite(k) = &at && v.is_boolean() && self.item(k).is_some_and(|i| i["default"].is_string()) { v.to_string().into() } else { v };
        // A key isn't kept.
        if !matches!(at, At::Provider(_, Of::Key)) { self.hopes.insert(at.clone(), v.clone()); }
        if let At::Provider(_, Of::Key) = &at { if let Some(e) = self.edits.get_mut(&at) { *e = TextEdit::default().secure(); } } else if let Some(t) = self.areas.get(&at).map(|a| a.text()).or(self.edits.get(&at).map(|e| e.text.as_str())) { self.sent.insert(at.clone(), t.into()); }
        let of = |o: &Of| match o { Of::Id => "id", Of::Name => "name", Of::Url => "baseUrl", Of::Api => "driver", Of::Key => "key", Of::Env => "keyEnv", Of::Window => "window", Of::Output => "maxOutput", Of::Inputs => "inputs", Of::Effort => "effort", Of::Heat => "temperature", Of::Auth | Of::Base => "" };
        let (m, p) = match &at {
            At::Lite(k) => ("_litemiyu/settings/set", json!({"key": k, "value": v})),
            At::Chat => ("_litemiyu/models/default", json!({"chat": v})),
            At::Sight => ("_litemiyu/models/default", json!({"vision": v})),
            At::Tier(i) => ("_litemiyu/models/default", json!({(&TIERS[*i].0[1..]): v})),
            At::Provider(id, o) => ("_litemiyu/providers/update", json!({"id": id, of(o): v})),
            At::Model(p, id, o) => ("_litemiyu/models/update", json!({"provider": p, "model": id, of(o): v})),
            At::Prompt => ("_litemiyu/prompt/set", if v.is_null() { json!({"reset": true}) } else { json!({"text": v}) }),
            At::Preset(id) => ("_litemiyu/presets/rename", json!({"preset": id, "name": v})),
            At::Has(p, f) => ("_litemiyu/presets/set", json!({"preset": p, "feature": f, "on": v})),
            At::Skill(n) => ("_litemiyu/skills/set", json!({"name": n, "on": v})),
            At::Tool(n) => ("_litemiyu/tools/set", json!({"name": n, "on": v})),
            At::Own(_) | At::Git(_) | At::New(_) | At::Unit(_) | At::All | At::Here | At::Page | At::Tab => return,
        };
        self.want(Ask::Put(at), m, p);
    }
    fn count_in(&mut self, k: String, u: String) {
        let Some(c) = u.chars().next() else { return };
        // It's as long as before, or a little longer where it doesn't come out even. The number can be changed after that.
        let secs = |c: char| match c { 'h' => 3600, 'm' => 60, _ => 1u64 };
        let n = self.now(&At::Lite(k.clone())).parse::<u64>().unwrap_or(0) * secs(self.unit(&k));
        self.units.insert(k.clone(), c);
        if n > 0 { self.put(At::Lite(k), format!("{}{c}", n.div_ceil(secs(c))).into()); }
    }
    /// What a time is counted in.
    pub fn unit(&self, k: &str) -> char { self.units.get(k).copied().or_else(|| span(&said(self.value(k)?)).1).or_else(|| span(str(&self.item(k)?["default"])).1).unwrap_or('m') }
    /// What it's to be, if LiteMiyu hasn't said yet that it is.
    pub fn hope(&self, at: &At) -> Option<&Value> { self.hopes.get(at) }
    /// What one of LiteMiyu's is, or is to be.
    pub fn value(&self, k: &str) -> Option<&Value> { let i = self.item(k)?; Some(match self.hope(&At::Lite(k.into())) { Some(Value::Null) => &i["default"], Some(v) => v, None => &i["value"] }) }
    fn new_one(&self, o: Of) -> String { self.edits.get(&At::New(o)).map_or(String::new(), |e| e.text.trim().to_owned()) }
    /// Adds what's written on the page for that. Something that's missing is said there.
    pub fn add(&mut self) {
        if self.waits(&Ask::Add).is_some() || self.wants.iter().any(|w| w.0 == Ask::Add) { return; }
        self.came.retain(|c| c.0 != Ask::Add && !matches!(c.0, Ask::Put(At::New(_))));
        let need = |s: &mut Self, o: Of, t: &str| { s.came.push((Ask::Put(At::New(o)), false, t.into())); s.go(At::New(o)); };
        match self.sub().cloned() {
            Some(Sub::Vendor(of)) => {
                let mut o = serde_json::Map::new();
                let auth = if of.is_some() { [Of::Key, Of::Env][self.auth.min(1)] } else { [Of::Key, Of::Env, Of::Auth][self.auth.min(2)] };
                if auth != Of::Auth {
                    // It's taken as it is: what's wrong with it, if anything, is for LiteMiyu to say.
                    let t = self.new_one(auth);
                    if t.is_empty() { return need(self, auth, if auth == Of::Key { tr("请填写密钥") } else { tr("请填写变量名") }); }
                    o.insert(if auth == Of::Key { "key" } else { "keyEnv" }.into(), t.into());
                }
                let v = match of {
                    Some((id, _)) => { o.insert("catalog".into(), id.into()); Value::Object(o) }
                    None => {
                        let url = self.new_one(Of::Url);
                        if url.is_empty() { return need(self, Of::Url, tr("请填写地址")); }
                        o.insert("baseUrl".into(), url.into());
                        o.insert("driver".into(), APIS[self.api.min(2)].0.into());
                        for (k, of) in [("id", Of::Id), ("name", Of::Name)] { let t = self.new_one(of); if !t.is_empty() { o.insert(k.into(), t.into()); } }
                        json!({"custom": o})
                    }
                };
                self.want(Ask::Add, "_litemiyu/providers/add", v);
            }
            Some(Sub::AddModel(p)) => {
                let id = self.new_one(Of::Id);
                if id.is_empty() { return need(self, Of::Id, tr("请填写模型名称")); }
                self.want(Ask::Add, "_litemiyu/models/add", json!({"provider": p, "model": id}));
            }
            Some(Sub::AddPreset) => { let n = self.new_one(Of::Name); self.want(Ask::Add, "_litemiyu/presets/create", json!({"name": n, "base": self.basis()})); }
            _ => {}
        }
    }
    /// What a new preset begins with: everything, nothing, or whichever of the two is nearer to the one that it's to be like.
    fn basis(&self) -> &'static str {
        let Some(t) = self.preset_ids().get(self.base).and_then(|p| self.trees.get(p)) else { return if self.base == 1 { "bare" } else { "full" } };
        let (on, all) = t["features"].as_array().into_iter().flatten().fold((0, 0), |n, f| (n.0 + (f["on"] == true) as usize, n.1 + 1));
        if on * 2 >= all { "full" } else { "bare" }
    }
    pub fn test(&mut self, id: String, model: Option<String>) {
        self.came.retain(|c| !matches!(c.0, Ask::Test(..) | Ask::Refresh(_)));
        let mut v = json!({"id": id});
        if let Some(m) = &model { v["model"] = m.clone().into(); }
        self.want(Ask::Test(id, model), "_litemiyu/providers/test", v);
    }
    pub fn refresh(&mut self, id: String) { self.came.retain(|c| !matches!(c.0, Ask::Test(..))); let v = json!({"id": id}); self.want(Ask::Refresh(id), "_litemiyu/providers/refresh", v); }
    pub fn every(&mut self, p: String) { let v = json!({"preset": p}); self.want(Ask::Every(p), "_litemiyu/presets/all", v); }
    /// Asks first. For a preset LiteMiyu itself has the words.
    pub fn may(&mut self, g: Gone) {
        let (title, about) = match &g {
            Gone::Provider(id) => (tr!("删除供应商 {}？", self.provider(id).map_or(id, |p| &p.name)), tr("密钥将保留在 secrets.toml 中。").into()),
            Gone::Model(_, id) => (tr!("删除模型 {}？", id), String::new()),
            Gone::Preset(p) => { let v = json!({"preset": p}); return self.want(Ask::May(p.clone()), "_litemiyu/presets/delete", v); }
        };
        self.sure = Some(Sure { title, about, yes: tr("删除").into(), bad: true, then: Then::Gone(g) });
    }
    pub fn remove(&mut self, g: Gone) {
        let (m, v) = match &g { Gone::Provider(id) => ("_litemiyu/providers/remove", json!({"id": id})), Gone::Model(p, id) => ("_litemiyu/models/remove", json!({"provider": p, "model": id})), Gone::Preset(p) => ("_litemiyu/presets/delete", json!({"preset": p, "how": "now"})) };
        self.want(Ask::Remove(g), m, v);
    }

    // ---------- What comes of it ----------

    pub fn provider(&self, id: &str) -> Option<&Provider> { self.providers.as_ref()?.iter().find(|p| p.id == id) }
    /// One of LiteMiyu's own.
    pub fn item(&self, key: &str) -> Option<&Value> { self.lite.as_ref()?["items"].as_array()?.iter().find(|i| i["key"] == key) }
    fn set_item(&mut self, v: Value) { if let Some(i) = self.lite.as_mut().and_then(|l| l["items"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["key"] == v["key"])) { *i = v; } }
    fn set_provider(&mut self, v: &Value) -> String {
        let p = Provider::of(v);
        let id = p.id.clone();
        if let Some(l) = &mut self.providers { match l.iter_mut().find(|o| o.id == id) { Some(o) => *o = p, None => l.push(p) } }
        id
    }
    /// Forgets what was written in a field that has been saved, unless something else has been written since.
    fn done(&mut self, at: &At, was: &str) {
        let (sent, on, now) = (self.sent.remove(at), self.typed.as_ref() == Some(at), self.now(at));
        let old = |t: &str| sent.as_deref() == Some(t) || t == was;
        if let Some(a) = self.areas.get(at) { if old(a.text()) && (!on || a.text().trim() != now.trim()) { self.areas.remove(at); } return; }
        if self.edits.get(at).is_some_and(|e| old(&e.text)) { self.edits.remove(at); }
        if on { let e = self.unwritten(at); self.edits.entry(at.clone()).or_insert(e); }
    }
    /// Takes the answer to what was asked. False if nobody waits for it any more.
    pub fn take(&mut self, n: u64, r: Result<Value, Fault>) -> bool {
        let Some((a, _)) = self.asked.remove(&n) else { return false };
        let mut kept = None;
        if let Ask::Put(at) = &a && self.waits(&a).is_none() && !self.wants.iter().any(|w| w.0 == a) { kept = self.hopes.remove(at); }
        let v = match r { Ok(v) => v, Err(mut e) => {
            // What was chosen stays there with what's wrong, so that it's plain that it isn't saved.
            if let Ask::Put(at @ (At::Chat | At::Sight | At::Tier(_))) = &a {
                e.text = if e.data["reason"] == "tier_unset" { tr!("没有保存：{}，先到模型分级里选", e.text) } else { tr!("没有保存：{}", e.text) };
                // What's known of the tiers here isn't so any more.
                if e.data["reason"] == "tier_unset" { self.read(List::Providers, true); }
                if let Some(v) = kept { self.hopes.entry(at.clone()).or_insert(v); }
            }
            self.failed(a, e);
            return true;
        } };
        match a {
            Ask::List(l) => match l {
                List::Lite => self.lite = Some(v),
                List::Providers => { self.providers = Some(v["providers"].as_array().into_iter().flatten().map(Provider::of).collect()); self.chosen(&v); if let Some(b) = v["broken"].as_str() { self.came.push((Ask::List(List::Providers), false, b.into())); } }
                List::Catalog => { if let Some(e) = v["error"].as_str() { self.came.push((Ask::List(List::Catalog), false, e.into())); } self.catalog = Some(v); }
                List::Presets => { self.presets = Some(v); self.read_trees(); }
                List::Tree(p) => {
                    if let Some((_, like)) = self.copies.take_if(|c| c.0 == p) {
                        let is = |t: &Value, f: &Value| t["features"].as_array().into_iter().flatten().find(|o| o["id"] == *f).map(|o| o["on"] == true);
                        for f in v["features"].as_array().into_iter().flatten() { if let Some(on) = is(&like, &f["id"]) && on != (f["on"] == true) { self.put(At::Has(p.clone(), said(&f["id"])), on.into()); } }
                    }
                    self.trees.insert(p, v);
                }
                List::Prompt => self.prompt = Some((str(&v["text"]).into(), v["builtin"] == true)),
                List::Skills => self.skills = Some(v),
                List::Tools => self.tools = Some(v),
            },
            Ask::Put(at) => {
                let was = self.now(&at);
                match &at {
                    At::Lite(k) => {
                        if k == "sessions.default" { (self.fresh, self.again) = (true, true); self.read(List::Presets, true); }
                        // Everything it says is in that language from now on.
                        if k == TONGUE {
                            self.again = true;
                            self.trees.clear();
                            self.came.clear();
                            for l in [List::Lite, List::Tools, List::Skills, List::Presets, List::Providers] { if match l { List::Tools => self.tools.is_some(), List::Skills => self.skills.is_some(), List::Presets => self.presets.is_some(), List::Providers => self.providers.is_some(), _ => true } { self.read(l, true); } }
                        }
                        self.set_item(v);
                    }
                    At::Chat | At::Sight | At::Tier(_) => { self.chosen(&v); self.fresh = true; }
                    At::Provider(..) | At::Model(..) => { self.set_provider(&v); self.fresh = true; }
                    At::Prompt => self.prompt = Some((str(&v["text"]).into(), v["builtin"] == true)),
                    At::Preset(old) => {
                        let new = str(&v["preset"]["id"]).to_owned();
                        for (s, _) in &mut self.subs { if *s == Sub::Preset(old.clone()) { *s = Sub::Preset(new.clone()); } }
                        self.preset_changed(&v);
                        if let Some(mut t) = self.trees.remove(old) { t["preset"] = v["preset"].clone(); self.trees.insert(new.clone(), t); }
                        self.edits.remove(&at);
                        if self.typed.as_ref() == Some(&at) { let to = At::Preset(new); self.focus = to.key(); self.edits.insert(to.clone(), TextEdit::new(str(&v["preset"]["name"]))); self.typed = Some(to); }
                        return true;
                    }
                    At::Has(p, _) => { self.trees.insert(p.clone(), v); self.fresh = true; }
                    At::Skill(n) => if let Some(i) = self.skills.as_mut().and_then(|l| l["skills"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["name"] == **n)) { *i = v["skill"].clone(); },
                    At::Tool(n) => if let Some(i) = self.tools.as_mut().and_then(|l| l["tools"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["name"] == **n)) { *i = v["tool"].clone(); },
                    _ => {}
                }
                if matches!(at, At::Skill(_) | At::Tool(_)) { self.trees.clear(); self.read_trees(); }
                self.done(&at, &was);
            }
            Ask::Add => {
                let sub = match self.subs.last().map(|s| s.0.clone()) {
                    Some(Sub::Vendor(_)) => { self.fresh = true; self.subs.clear(); Some(Sub::Provider(self.set_provider(&v))) }
                    Some(Sub::AddModel(p)) => { let id = self.new_one(Of::Id); self.set_provider(&v); self.subs.pop(); Some(Sub::Model(p, id)) }
                    Some(Sub::AddPreset) => {
                        let id = said(&v["preset"]["id"]);
                        self.copies = self.preset_ids().get(self.base).filter(|_| self.base > 1).and_then(|p| Some((id.clone(), self.trees.get(p)?.clone())));
                        self.preset_changed(&v);
                        self.subs.clear();
                        Some(Sub::Preset(id))
                    }
                    _ => { self.set_provider(&v); None }
                };
                self.forget_new();
                if let Some(s) = sub { self.open(s); }
            }
            Ask::Refresh(ref id) => {
                self.set_provider(&v);
                let n = self.provider(id).map_or(0, |p| p.models.len());
                let error = v["modelsError"].as_str().map(str::to_owned);
                if error.is_none() { self.came.push((a, true, tr!("连接成功，找到 {} 个模型", n))); }
            }
            Ask::Test(..) => self.came.push((a, v["ok"] == true, str(&v["detail"]).into())),
            Ask::Remove(g) => {
                self.fresh = true;
                match g { Gone::Provider(_) => self.read(List::Providers, true), Gone::Model(..) => { self.set_provider(&v); } Gone::Preset(_) => self.preset_changed(&v) }
                self.back();
            }
            Ask::May(p) => { let k = &v["ask"]; self.sure = Some(Sure { title: str(&k["title"]).into(), about: str(&k["text"]).into(), yes: str(&k["choices"][0]).into(), bad: true, then: Then::Gone(Gone::Preset(p)) }); }
            Ask::Every(p) => { self.trees.insert(p, v); self.fresh = true; }
        }
        true
    }
    /// Which models were chosen.
    fn chosen(&mut self, v: &Value) {
        (self.chat, self.sight) = (said(&v["chat"]), said(&v["vision"]));
        self.tiers = (self.can["models"].as_u64().unwrap_or(0) > 2).then(|| TIERS.map(|t| said(&v[&t.0[1..]])));
        self.shared = v["shared"].as_array().into_iter().flatten().map(said).collect();
    }
    /// It stands for a tier that has no model any more, or is that tier, and nobody can talk until that's mended.
    pub fn is_lost(&self, at: &At) -> bool {
        // What just went wrong with it says that already.
        let Some(t) = self.tiers.as_ref().filter(|_| self.came(&Ask::Put(at.clone())).is_none_or(|c| c.0)) else { return false };
        let bare = |of: &str| TIERS.iter().zip(t).any(|(n, m)| n.0 == of && m.is_empty());
        match at { At::Chat => bare(&self.now(at)), At::Sight => bare(&self.now(at)), At::Tier(i) => self.now(at).is_empty() && t[*i].is_empty() && [&self.chat, &self.sight].iter().any(|c| **c == TIERS[*i].0), _ => false }
    }
    /// Whether this chosen model is one that's shared with other programs, and so can't be cleared here.
    pub fn is_shared(&self, at: &At) -> bool { let of = match at { At::Chat => "chat", At::Sight => "vision", At::Tier(i) => &TIERS[*i].0[1..], _ => return false }; self.shared.iter().any(|s| s == of) }
    fn preset_changed(&mut self, v: &Value) { self.set_item(v["setting"].clone()); self.again = true; self.read(List::Presets, true); }
    /// What went wrong is said beside what it's about.
    fn failed(&mut self, a: Ask, e: Fault) {
        // It was taken back.
        if e.code == -32800 { return; }
        let a = match (&a, str(&e.data["field"])) { (Ask::Add, f) => { let o = match f { "name" => Of::Name, "id" | "model" => Of::Id, "baseUrl" => Of::Url, "key" => Of::Key, "keyEnv" => Of::Env, _ => Of::Auth }; if o == Of::Auth { a } else { Ask::Put(At::New(o)) } } _ => a };
        if let Ask::Put(at @ At::New(_)) = &a { self.go(at.clone()); }
        // A line that nobody writes in any more is as it was, and what was wrong is still said. A long text stays.
        if let Ask::Put(at) = &a { self.sent.remove(at); if self.typed.as_ref() != Some(at) && !matches!(at, At::New(_)) { self.edits.remove(at); } }
        self.came.retain(|c| c.0 != a);
        self.came.push((a, false, e.text));
    }
    /// LiteMiyu isn't there to be asked.
    pub fn unasked(&mut self, a: Ask) { self.failed(a, Fault { code: 0, text: tr("LiteMiyu 没有在运行").into(), data: Value::Null }); }

    // ---------- Where one is, and what's written there ----------

    /// What's written for something new is only for as long as that page is open.
    fn forget_new(&mut self) { self.edits.retain(|a, _| !matches!(a, At::New(_) | At::Here)); self.came.retain(|c| c.0 != Ask::Add && !matches!(c.0, Ask::Put(At::New(_)))); (self.auth, self.api, self.base) = (0, 0, 0); }
    pub fn open(&mut self, s: Sub) {
        self.forget_new();
        match &s { Sub::Preset(p) => self.read(List::Tree(p.clone()), false), Sub::Vendors => self.read(List::Catalog, false), _ => {} }
        // What's to be written first can be at once.
        let first = match &s { Sub::Vendor(None) => Some(At::New(Of::Url)), Sub::Vendor(_) => Some(At::New(Of::Key)), Sub::AddModel(_) => Some(At::New(Of::Id)), Sub::AddPreset => Some(At::New(Of::Name)), Sub::Vendors if self.has_vendors() => Some(At::Here), _ => None };
        self.subs.push((s, self.scroll.at));
        self.focus = "back".into();
        self.arrive(0.0);
        if let Some(at) = first { self.go(at); }
    }
    /// The same, in place of what was looked at. Where the list is beside it, that stays as it is.
    pub fn show(&mut self, s: Sub) { if self.subs.len() == 1 && self.sub() == Some(&s) { return; } self.subs.clear(); self.open(s); }
    /// What's looked at is one of the list beside it, and not something that was opened from there.
    pub fn is_flat(&self) -> bool { self.subs.is_empty() || self.split && self.subs.len() == 1 && matches!(self.sub(), Some(Sub::Provider(_) | Sub::Preset(_))) }
    /// The provider or the preset that's looked at. Where the list is beside it, that's the first of them unless another one was chosen.
    pub fn looked(&self) -> Option<String> {
        if let Some(Sub::Provider(p) | Sub::Preset(p) | Sub::Model(p, _) | Sub::AddModel(p)) = self.subs.first().map(|s| &s.0) { return Some(p.clone()); }
        if self.page == Some(Topic::Presets) { self.preset_ids().into_iter().next() } else { self.providers.as_ref()?.first().map(|p| p.id.clone()) }
    }
    /// To what this was opened from. False if there's nothing.
    pub fn back(&mut self) -> bool { let Some((_, at)) = self.subs.pop() else { return false }; self.forget_new(); self.arrive(at); true }
    pub fn turn(&mut self, p: Topic) {
        if self.page != Some(p) || !self.subs.is_empty() { self.forget_new(); self.subs.clear(); self.arrive(0.0); }
        if self.page != Some(p) { (self.tab, self.side) = (0, Scroll::default()); }
        self.page = Some(p);
        self.edits.remove(&At::All);
        self.read_page(p, false);
    }
    /// How high it is isn't known yet, so what it may be scrolled to isn't either.
    fn arrive(&mut self, at: f32) { self.unhope(); self.came.retain(|c| !matches!(c.0, Ask::Test(..) | Ask::Refresh(_) | Ask::Put(_))); self.leave(); self.scroll.fit(self.scroll.view, f32::MAX); self.scroll.to(at); }
    /// What wasn't saved is let go of.
    fn unhope(&mut self) { for a in [At::Chat, At::Sight, At::Tier(0), At::Tier(1), At::Tier(2)] { if self.waits(&Ask::Put(a.clone())).is_none() && !self.wants.iter().any(|w| w.0 == Ask::Put(a.clone())) { self.hopes.remove(&a); } } }
    /// What's looked for in all of them.
    pub fn sought(&self) -> &str { self.edits.get(&At::All).map_or("", |e| e.text.trim()) }
    /// What's in a field when nobody has written there.
    pub fn now(&self, at: &At) -> String {
        match at {
            At::Lite(k) => { let v = self.value(k).map_or(String::new(), said); if self.item(k).is_some_and(|i| i["kind"] == "duration") { span(&v).0.into() } else { v } }
            At::Own(n) => self.own.get(n).cloned().unwrap_or_default(),
            at if let Some(v) = self.hope(at) => said(v),
            At::Chat => self.chat.clone(), At::Sight => self.sight.clone(), At::Tier(i) => self.tiers.as_ref().map_or(String::new(), |t| t[*i].clone()),
            At::Provider(id, o) => self.provider(id).map_or(String::new(), |p| match o { Of::Name => p.name.clone(), Of::Url => p.url.clone(), Of::Api => p.driver.clone(), _ => String::new() }),
            At::Model(p, id, o) => self.provider(p).and_then(|p| p.model(id)).map_or(String::new(), |m| { let v = match o { Of::Window => &m.window, Of::Output => &m.output, Of::Inputs => &m.inputs, Of::Effort => &m.effort, Of::Heat => &m.heat, _ => return String::new() }; if v.own { v.now.to_string() } else { String::new() } }),
            At::Prompt => self.prompt.as_ref().map_or(String::new(), |p| p.0.clone()),
            At::Preset(id) => self.trees.get(id).map_or(String::new(), |t| str(&t["preset"]["name"]).into()),
            _ => String::new(),
        }
    }
    /// Something else is written there than what's set.
    pub fn differs(&self, at: &At) -> bool {
        if let Some(a) = self.areas.get(at) { return a.text().trim() != self.now(at).trim(); }
        !matches!(at, At::New(_) | At::All | At::Here) && self.edits.get(at).is_some_and(|e| e.text.trim() != self.now(at).trim())
    }
    /// Something was written and not saved, nor is on its way.
    pub fn is_unsaved(&self) -> bool { self.areas.keys().chain(self.edits.keys()).any(|a| self.hope(a).is_none() && self.differs(a)) || self.edits.iter().any(|(a, e)| matches!(a, At::New(_)) && !e.text.trim().is_empty()) }
    /// What's written in a field, as LiteMiyu is to have it.
    pub fn written(&self, at: &At) -> Option<Value> {
        let t = match self.areas.get(at) { Some(a) => a.text().to_owned(), None => self.edits.get(at)?.text.trim().to_owned() };
        let number = match at { At::Lite(k) => self.item(k).is_some_and(|i| i["kind"] == "int"), At::Model(_, _, Of::Heat) => true, _ => false };
        // Without anything in it, it's as if nobody had set it. A preset has to be called something, and LiteMiyu says so.
        if t.trim().is_empty() && !matches!(at, At::Preset(_)) { return Some(Value::Null); }
        if let At::Lite(k) = at && self.item(k).is_some_and(|i| i["kind"] == "duration") && t.bytes().all(|b| b.is_ascii_digit()) { return Some(format!("{t}{}", self.unit(k)).into()); }
        Some(match t.parse::<i64>().map(Value::from).or_else(|_| t.parse::<f64>().map(Value::from)) { Ok(n) if number && !n.is_null() => n, _ => t.into() })
    }
    /// A field with what's set in it. What's written in one for a key can't be seen.
    fn unwritten(&self, at: &At) -> TextEdit { if matches!(at, At::Provider(_, Of::Key) | At::New(Of::Key)) { TextEdit::default().secure() } else { TextEdit::new(&self.now(at)) } }
    /// Begins to write there, with what's set.
    pub fn begin(&mut self, at: &At, all: bool) {
        self.typed = Some(at.clone());
        if self.areas.contains_key(at) { return; }
        let e = self.unwritten(at);
        let e = self.edits.entry(at.clone()).or_insert(e);
        if all { e.set_selection(0, usize::MAX); }
    }
    fn has_vendors(&self) -> bool { self.catalog.as_ref().is_some_and(|c| c["all"].as_array().is_some_and(|a| !a.is_empty())) }
    /// The keys are for this from now on.
    fn go(&mut self, at: At) { self.focus = at.key(); self.seek = true; self.begin(&at, true); }
    /// Where something that's typed goes when no field has the keys: what's looked for on this page.
    pub fn looks(&self) -> Option<At> { match self.sub() { None => Some(At::All), Some(Sub::Vendors) => self.has_vendors().then_some(At::Here), Some(Sub::Provider(p)) if self.provider(p).is_some_and(|p| p.models.len() > FEW) => Some(At::Here), _ => None } }
    /// Nobody writes there any more, and what was written is saved. Only what's new waits for its button.
    pub fn leave(&mut self) {
        let Some(at) = self.typed.take() else { return };
        if matches!(at, At::New(_) | At::All | At::Here) { return; }
        if self.differs(&at) { self.commit(at); } else { self.edits.remove(&at); }
    }
    /// Saves what's written there.
    pub fn commit(&mut self, at: At) { if self.differs(&at) && let Some(v) = self.written(&at) { if matches!(at, At::Own(_)) { self.todo.push((at, v)); } else { self.put(at, v); } } }
    /// What came of one of this program's own.
    pub fn own_came(&mut self, at: &At, bad: Option<String>) {
        self.came.retain(|c| c.0 != Ask::Put(at.clone()));
        if self.typed.as_ref() != Some(at) { self.edits.remove(at); }
        if let Some(b) = bad { self.came.push((Ask::Put(at.clone()), false, b)); }
    }
    /// Another part of the page.
    pub fn part(&mut self, n: usize) { if self.tab != n { self.forget_new(); self.subs.clear(); self.arrive(0.0); self.tab = n; } }
    /// Something is still being saved.
    pub fn is_saving(&self) -> bool { self.asked.values().any(|q| matches!(q.0, Ask::Put(_))) }
    /// The models one can choose for this: what they're called for LiteMiyu, their name, and whose they are.
    pub fn choices(&self, at: &At) -> Vec<(String, String, String)> {
        let fits = |m: &Model| m.usable && (*at != At::Sight || m.images);
        // A tier stands for its model, and can be chosen once it has one.
        let tiers = self.tiers.iter().filter(|_| matches!(at, At::Chat | At::Sight)).flatten().zip(TIERS).filter_map(|(id, t)| { let (p, m) = id.split_once('/')?; let p = self.provider(p)?; let m = p.model(m).filter(|m| fits(m))?; Some((t.0.to_owned(), format!("@{}", tr(t.1)), format!("{}/{}", p.name, m.name))) });
        tiers.chain(self.providers.iter().flatten().flat_map(|p| p.models.iter().filter(|m| fits(m)).map(|m| (format!("{}/{}", p.id, m.id), m.name.to_string(), p.name.clone())))).collect()
    }
    /// What a chosen model is called.
    pub fn called(&self, id: &str) -> String {
        if id.is_empty() { return tr("未设置").into(); }
        if let Some(t) = TIERS.iter().find(|t| t.0 == id) { return tr(t.1).into(); }
        id.split_once('/').and_then(|(p, m)| self.provider(p)?.model(m)).map_or(id.into(), |m| m.name.to_string())
    }
}
/// Whether this has all the words that are looked for.
pub fn has(find: &str, v: &[&str]) -> bool { let all = v.join("\n").to_lowercase(); find.to_lowercase().split_whitespace().all(|w| all.contains(w)) }

#[cfg(test)]
mod tests {
    use super::*;
    fn relay(models: &[&str]) -> Value { json!({"id": "relay", "name": "中转站", "driver": "openai-chat", "baseUrl": "http://x/v1", "key": "secret", "usable": true, "reason": null, "models": models.iter().map(|m| json!({"id": m, "name": m, "selectable": true, "images": *m != "blind", "efforts": ["off", "low"], "custom": false, "inputs": {"value": ["text", "image"], "own": null, "inherited": ["text", "image"], "sourceLabel": "默认"}, "window": {"value": 128000, "own": 128000, "inherited": null, "sourceLabel": "默认"}, "temperature": {"value": null, "own": null, "inherited": null, "supported": false}})).collect::<Vec<_>>()}) }
    /// As if LiteMiyu had answered all that's asked, one after the other.
    fn answer(s: &mut Settings, f: impl Fn(&str, &Value) -> Result<Value, Fault>) { let mut n = 0; while !s.wants.is_empty() { for (a, m, v) in std::mem::take(&mut s.wants) { n += 1; s.asked.insert(n, (a, Instant::now())); assert!(s.take(n, f(m, &v))); } } }
    fn all() -> Settings { Settings::new(json!({"settings": 1, "models": 2, "presets": 3, "skills": 1})) }
    fn fault(field: &str, text: &str) -> Fault { Fault { code: -32602, text: text.into(), data: json!({"field": field}) } }
    fn write(s: &mut Settings, at: &At, t: &str) { s.begin(at, true); s.edits.get_mut(at).unwrap().insert(t); }

    #[test]
    fn a_switch_says_what_it_changes() {
        crate::words::set(crate::words::Tongue::Zh);
        assert_eq!(told(&json!({"name": "web", "summary": "搜索网页、读取网页"})), Some("开启后 AI 可以搜索和读取网页"));
        assert!(told(&json!({"name": "skill-creator", "source": "builtin"})).is_some());
        // Somebody's own is described by themselves, whatever it's called.
        assert_eq!([told(&json!({"name": "skill-creator", "source": "user"})), told(&json!({"name": "web", "source": "user"})), told(&json!({"name": "sql", "source": "user"}))], [None; 3]);
    }
    #[test]
    fn a_page_is_read_once_and_only_if_that_can_be_asked() {
        let mut s = all();
        s.turn(Topic::Models); s.turn(Topic::Models);
        assert_eq!(s.wants.len(), 1);
        answer(&mut s, |_, _| Ok(json!({"providers": [relay(&["a/b", "blind"])], "chat": "relay/a/b", "vision": null})));
        assert_eq!((s.called(&s.chat), s.called(""), s.called("@lite"), s.called("relay/gone")), ("a/b".into(), "未设置".into(), "轻量".into(), "relay/gone".into()));
        assert_eq!((s.choices(&At::Chat).len(), s.choices(&At::Sight).len()), (2, 1));
        s.turn(Topic::Skills);
        assert_eq!(s.wants.iter().map(|w| w.1).collect::<Vec<_>>(), ["_litemiyu/settings/list", "_litemiyu/skills/list"]);
        let old = Settings::new(json!({"presets": 2}));
        assert!(!old.knows(Topic::Presets) && !old.knows(Topic::Prompt) && old.knows(Topic::Look));
        assert!(Settings::new(json!({"settingsError": {"message": "x"}})).knows(Topic::Models));
    }
    #[test]
    fn what_was_written_is_checked() {
        let mut s = all();
        let line = |v: i64| json!({"key": "compaction.line", "kind": "int", "value": v, "default": 80, "isDefault": v == 80});
        s.lite = Some(json!({"items": [line(80)]}));
        let at = At::Lite("compaction.line".into());
        write(&mut s, &at, "300");
        assert!(s.differs(&at) && s.is_unsaved());
        let v = s.written(&at).unwrap();
        assert_eq!(v, json!(300));
        s.put(at.clone(), v);
        answer(&mut s, |_, _| Err(fault("value", "应为 0 到 100 的整数")));
        assert_eq!((s.now(&at).as_str(), s.edits[&at].text.as_str(), s.came(&Ask::Put(at.clone()))), ("80", "300", Some((false, "应为 0 到 100 的整数"))));
        write(&mut s, &at, "70 ");
        s.put(at.clone(), s.written(&at).unwrap());
        answer(&mut s, |_, p| Ok(line(p["value"].as_i64().unwrap())));
        assert_eq!((s.now(&at).as_str(), s.came(&Ask::Put(at.clone())), s.is_unsaved()), ("70", None, false));
        // Taken back by its button while it's still written in.
        s.begin(&at, true);
        s.put(at.clone(), Value::Null);
        answer(&mut s, |_, _| Ok(line(80)));
        assert_eq!((s.edits[&at].text.as_str(), s.is_unsaved()), ("80", false));
        // Without anything in it, it's as it was at first.
        write(&mut s, &at, " ");
        assert_eq!(s.written(&at), Some(Value::Null));
        // Whoever goes on to something else has saved it.
        s.leave();
        assert!(s.wants.len() == 1 && !s.is_unsaved());
        answer(&mut s, |_, p| { assert_eq!(p["value"], Value::Null); Ok(line(80)) });
        write(&mut s, &at, "300");
        s.leave();
        answer(&mut s, |_, _| Err(fault("value", "x")));
        assert!(!s.edits.contains_key(&at) && s.now(&at) == "80" && s.came(&Ask::Put(at.clone())).is_some(), "nobody writes there any more, so it's as it was");
    }
    #[test]
    fn a_switch_is_turned_at_once_and_back_if_that_goes_wrong() {
        let mut s = all();
        s.skills = Some(json!({"skills": [{"name": "a", "on": true}]}));
        let at = At::Skill("a".into());
        let on = |s: &Settings| s.hope(&at).map_or(s.skills.as_ref().unwrap()["skills"][0]["on"] == true, |h| *h == true);
        s.put(at.clone(), false.into());
        assert!(!on(&s));
        // It's turned again before the first answer is there.
        for (i, (a, ..)) in std::mem::take(&mut s.wants).into_iter().enumerate() { s.asked.insert(i as u64, (a, Instant::now())); }
        s.put(at.clone(), true.into());
        s.take(0, Ok(json!({"skill": {"name": "a", "on": false}})));
        assert!(on(&s));
        answer(&mut s, |_, _| Err(fault("name", "x")));
        assert!(!on(&s) && s.came(&Ask::Put(at.clone())) == Some((false, "x")));
    }
    #[test]
    fn a_time_is_a_number_and_what_it_counts() {
        let mut s = all();
        let item = |v: &str| json!({"key": "jobs.max_running", "kind": "duration", "value": v, "default": "2h"});
        s.lite = Some(json!({"items": [item("90m")]}));
        let (at, unit) = (At::Lite("jobs.max_running".into()), At::Unit("jobs.max_running".into()));
        assert_eq!((s.now(&at).as_str(), s.unit("jobs.max_running")), ("90", 'm'));
        write(&mut s, &at, "30");
        s.leave();
        answer(&mut s, |_, p| { assert_eq!(p["value"], "30m"); Ok(item("30m")) });
        s.put(unit.clone(), "h".into());
        answer(&mut s, |_, p| { assert_eq!(p["value"], "1h"); Ok(item("1h")) });
        assert_eq!((s.now(&at).as_str(), s.unit("jobs.max_running")), ("1", 'h'));
        write(&mut s, &at, "0");
        s.leave();
        answer(&mut s, |_, p| { assert_eq!(p["value"], "0h"); Ok(item("0")) });
        // Without end there's nothing to count, and it's only kept for the next number.
        s.put(unit, "s".into());
        assert_eq!((s.wants.len(), s.now(&at).as_str(), s.unit("jobs.max_running")), (0, "0", 's'));
        assert_eq!((span("2h"), span("0"), span("")), (("2", Some('h')), ("0", None), ("", None)));
    }
    #[test]
    fn a_few_switches_have_no_page_of_their_own() {
        let mut s = all();
        let of = |n: usize| Some(json!({"skills": (0..n).map(|i| json!({"name": i.to_string()})).collect::<Vec<_>>()}));
        s.skills = of(LONE);
        assert!(s.is_lone(Topic::Skills) && s.is_lone(Topic::Tools) && !s.is_lone(Topic::Look) && s.pages().count() == TOPICS.len() - 2);
        s.skills = of(LONE + 1);
        assert!(!s.is_lone(Topic::Skills));
        // One of LiteMiyu's own is where it belongs.
        s.skills = of(LONE);
        s.lite = Some(json!({"items": [{"key": "skills.agents_dir"}, {"key": "tool.block_dangerous"}, {"key": "new.one"}]}));
        assert!(!s.is_lone(Topic::Skills) && s.is_lone(Topic::Tools));
        assert_eq!([place("profile.about"), place("jobs.max_running"), place("new.one")], [Topic::Prompt, Topic::Common, Topic::Common]);
    }
    #[test]
    fn tiers_are_there_once_it_tells_of_them() {
        let mut s = all();
        s.turn(Topic::Models);
        answer(&mut s, |_, _| Ok(json!({"providers": [], "chat": "@lite"})));
        assert_eq!((s.tabs(), s.now(&At::Chat).as_str(), s.is_shared(&At::Chat)), (2, "@lite", false));
        let mut s = Settings::new(json!({"settings": 1, "models": 3}));
        s.turn(Topic::Models);
        let mut list = json!({"providers": [relay(&["a", "b", "c"])], "chat": "@lite", "vision": null, "flagship": "relay/a", "normal": null, "lite": "relay/b", "shared": ["lite"]});
        for i in 1..3 { list["providers"][0]["models"][i]["images"] = false.into(); }
        answer(&mut s, |_, _| Ok(list.clone()));
        let now = |s: &Settings| [At::Chat, At::Sight, At::Tier(0), At::Tier(1), At::Tier(2)].map(|a| format!("{}{}", s.now(&a), if s.is_shared(&a) { "*" } else { "" })).join(" ");
        // Where the one for conversations is from doesn't depend on the tier it names.
        assert_eq!((s.tabs(), now(&s).as_str()), (3, "@lite  relay/a  relay/b*"));
        // One without a model can't be chosen, and for pictures its model has to see them.
        let of = |s: &Settings, a: At| s.choices(&a).iter().map(|c| c.0.clone()).collect::<Vec<_>>().join(" ");
        assert_eq!([At::Chat, At::Sight, At::Tier(1)].map(|a| of(&s, a)), ["@flagship @lite relay/a relay/b relay/c", "@flagship relay/a", "relay/a relay/b relay/c"]);
        s.put(At::Tier(1), "relay/c".into());
        answer(&mut s, |_, p| { assert_eq!(p, &json!({"normal": "relay/c"})); Err(fault("normal", "应为列表中的模型")) });
        assert_eq!((now(&s).as_str(), s.came(&Ask::Put(At::Tier(1)))), ("@lite  relay/a relay/c relay/b*", Some((false, "没有保存：应为列表中的模型"))));
        s.turn(Topic::Common);
        s.turn(Topic::Models);
        s.wants.clear();
        assert_eq!((now(&s).as_str(), s.came(&Ask::Put(At::Tier(1)))), ("@lite  relay/a  relay/b*", None));
        // Once it's cleared here, what's shared is in the same answer.
        s.put(At::Tier(0), Value::Null);
        answer(&mut s, |_, p| { assert_eq!(p, &json!({"flagship": null})); Ok(json!({"chat": "@lite", "vision": null, "flagship": "relay/c", "normal": null, "lite": "relay/b", "shared": ["flagship", "lite"]})) });
        assert_eq!((now(&s).as_str(), s.wants.len()), ("@lite  relay/c*  relay/b*", 0));
        // A tier that's cleared while something stands for it.
        s.put(At::Tier(2), Value::Null);
        answer(&mut s, |_, _| Ok(json!({"chat": "@lite", "vision": null, "flagship": "relay/c", "normal": null, "lite": null, "shared": ["flagship"]})));
        assert_eq!([At::Chat, At::Sight, At::Tier(0), At::Tier(1), At::Tier(2)].map(|a| s.is_lost(&a)), [true, false, false, false, true]);
        s.put(At::Sight, "@normal".into());
        answer(&mut s, |m, _| if m == "_litemiyu/providers/list" { Ok(list.clone()) } else { Err(Fault { code: -32602, text: "@普通 未设置模型".into(), data: json!({"field": "vision", "reason": "tier_unset"}) }) });
        assert_eq!((s.now(&At::Sight).as_str(), s.came(&Ask::Put(At::Sight))), ("@normal", Some((false, "没有保存：@普通 未设置模型，先到模型分级里选"))));
    }
    #[test]
    fn a_preset_can_begin_like_another_one() {
        let mut s = all();
        let tree = |id: &str, on: [bool; 3]| json!({"preset": {"id": id, "name": id}, "features": [{"id": "web", "on": on[0]}, {"id": "view", "on": on[1]}, {"id": "jobs", "on": on[2]}]});
        s.presets = Some(json!({"presets": [{"id": "full"}, {"id": "bare"}, {"id": "只读"}]}));
        s.trees.insert("只读".into(), tree("只读", [false, true, true]));
        s.page = Some(Topic::Presets);
        s.open(Sub::AddPreset);
        s.base = 2;
        write(&mut s, &At::New(Of::Name), "新的");
        s.add();
        let set = std::cell::RefCell::new(vec![]);
        answer(&mut s, |m, p| Ok(match m {
            "_litemiyu/presets/create" => { assert_eq!(p, &json!({"name": "新的", "base": "full"})); json!({"created": true, "preset": {"id": "新的", "name": "新的"}}) }
            "_litemiyu/presets/tree" => tree(p["preset"].as_str().unwrap(), [true; 3]),
            "_litemiyu/presets/set" => { set.borrow_mut().push((p["feature"].clone(), p["on"].clone())); tree("新的", [false, true, true]) }
            _ => json!({"presets": [{"id": "full"}, {"id": "bare"}, {"id": "只读"}, {"id": "新的"}]}),
        }));
        assert_eq!((set.into_inner(), s.sub(), s.trees["新的"]["features"][0]["on"].clone()), (vec![("web".into(), false.into())], Some(&Sub::Preset("新的".into())), false.into()));
    }
    #[test]
    fn a_long_text_is_what_was_saved() {
        let mut s = all();
        s.turn(Topic::Prompt);
        answer(&mut s, |_, _| Ok(json!({"text": "", "builtin": true})));
        let area = |t: &str| { let mut a = Area::default(); a.set(t); a };
        s.areas.insert(At::Prompt, area("一\n二\n"));
        s.begin(&At::Prompt, false);
        assert!(s.differs(&At::Prompt));
        s.put(At::Prompt, s.written(&At::Prompt).unwrap());
        answer(&mut s, |_, p| { assert_eq!(p["text"], "一\n二\n"); Ok(json!({"text": "一\n二", "builtin": false})) });
        assert!(s.areas.contains_key(&At::Prompt) && !s.is_unsaved(), "the caret stays where it is");
        s.put(At::Prompt, Value::Null);
        answer(&mut s, |_, p| { assert_eq!(p["reset"], true); Ok(json!({"text": "", "builtin": true})) });
        assert!(!s.areas.contains_key(&At::Prompt) && s.prompt == Some((String::new(), true)));
    }
    #[test]
    fn a_key_is_never_kept() {
        let mut s = all();
        s.turn(Topic::Models);
        answer(&mut s, |_, _| Ok(json!({"providers": [relay(&["m"])]})));
        s.open(Sub::Provider("relay".into()));
        let at = At::Provider("relay".into(), Of::Key);
        for good in [true, false] {
            write(&mut s, &at, "sk-secret");
            assert!(s.edits[&at].secret);
            s.put(at.clone(), s.written(&at).unwrap());
            answer(&mut s, |_, p| if good { assert_eq!(p["key"], "sk-secret"); Ok(relay(&["m"])) } else { Err(fault("key", "x")) });
            assert!(s.edits[&at].text.is_empty() && s.edits[&at].secret && !s.is_unsaved());
        }
    }
    #[test]
    fn something_new_is_added_and_then_seen() {
        let mut s = all();
        s.turn(Topic::Models);
        answer(&mut s, |_, _| Ok(json!({"providers": []})));
        s.open(Sub::Vendors); s.wants.clear();
        s.open(Sub::Vendor(None));
        s.add();
        assert_eq!((s.wants.len(), s.came(&Ask::Put(At::New(Of::Key)))), (0, Some((false, "请填写密钥"))));
        write(&mut s, &At::New(Of::Key), "k");
        write(&mut s, &At::New(Of::Url), "relay.example");
        s.add();
        answer(&mut s, |_, _| Err(fault("baseUrl", "地址应以 http:// 开头")));
        assert_eq!(s.came(&Ask::Put(At::New(Of::Url))), Some((false, "地址应以 http:// 开头")));
        write(&mut s, &At::New(Of::Url), "http://x/v1");
        s.add();
        answer(&mut s, |_, p| { assert_eq!(p, &json!({"custom": {"key": "k", "baseUrl": "http://x/v1", "driver": "openai-chat"}})); let mut v = relay(&[]); v["modelsError"] = "连不上".into(); Ok(v) });
        assert_eq!((s.sub(), s.edits.len()), (Some(&Sub::Provider("relay".into())), 0));
        assert_eq!(s.provider("relay").unwrap().error.as_deref(), Some("连不上"));
        assert!(s.fresh && s.back() && !s.back());
    }
    #[test]
    fn a_preset_goes_only_after_it_was_asked() {
        let mut s = all();
        s.turn(Topic::Presets);
        s.wants.clear();
        s.open(Sub::Preset("只读".into()));
        let says = |m: &str, p: &Value| Ok(match (m, p["how"] == "now") { ("_litemiyu/presets/delete", false) => json!({"deleted": false, "ask": {"title": "删除「只读」？", "text": "x", "choices": ["删除", "取消"]}}), ("_litemiyu/presets/delete", _) => json!({"deleted": true, "setting": {"key": "sessions.default"}}), ("_litemiyu/presets/rename", _) => json!({"renamed": true, "preset": {"id": "看图", "name": "看图"}}), ("_litemiyu/presets/tree", _) => json!({"preset": {"id": "只读", "name": "只读"}}), _ => json!({"presets": []}) });
        answer(&mut s, says);
        s.put(At::Preset("只读".into()), "看图".into());
        answer(&mut s, says);
        assert_eq!((s.sub(), s.now(&At::Preset("看图".into())).as_str()), (Some(&Sub::Preset("看图".into())), "看图"));
        s.may(Gone::Preset("看图".into()));
        assert!(s.sure.is_none());
        answer(&mut s, says);
        assert_eq!(s.sure.as_ref().map(|s| (s.title.as_str(), s.yes.as_str())), Some(("删除「只读」？", "删除")));
        s.remove(Gone::Preset("看图".into()));
        answer(&mut s, says);
        assert!(s.sub().is_none() && s.again);
    }
    #[test]
    fn an_answer_that_comes_too_late_changes_nothing() { let mut s = all(); assert!(!s.take(7, Ok(json!({"items": []}))) && s.lite.is_none()); }
    #[test]
    fn settings_are_found_by_any_of_their_words() { assert!(has("压缩 线", &["压缩触发线", "compaction.line"]) && has("LINE", &["x", "compaction.line"]) && !has("压缩 圆角", &["压缩"])); }
}
