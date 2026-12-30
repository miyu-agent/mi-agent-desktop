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
pub enum Topic { Common, Look, Lite, Models, Presets, Prompt, Skills, Git }
pub const TOPICS: [(Topic, Sign, &str); 8] = [(Topic::Common, Sign::Gear, zh!("通用")), (Topic::Look, Sign::Sun, zh!("外观")), (Topic::Lite, Sign::Term, "LiteMiyu"), (Topic::Models, Sign::Chip, zh!("供应商和模型")), (Topic::Presets, Sign::Set, zh!("预设")), (Topic::Prompt, Sign::Pen, zh!("提示词")), (Topic::Skills, Sign::Bulb, zh!("技能和工具")), (Topic::Git, Sign::Branch, "Git")];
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
pub enum At { /** Of this program, by its name in the file. */ Own(&'static str), /** Of this program too, and kept with what it remembers. */ Git(&'static str), /** Of LiteMiyu, by its key. */ Lite(String), Chat, Sight, Provider(String, Of), Model(String, String, Of), Prompt, /** What this preset is called. */ Preset(String), /** Whether it has this. */ Has(String, String), Skill(String), Tool(String), /** Of what's to be added. */ New(Of), /** What's looked for in all settings, and in the list on this page. */ All, Here }
impl At { /** What it's called in the window. */ pub fn key(&self) -> String { format!("at-{self:?}") } }

/// What a press does.
#[derive(Clone, PartialEq, Debug)]
pub enum Press { /** Opens the window. */ Begin(Topic), Turn(Topic), Open(Sub), Back, /** Writes in it. */ Field(At), Save(At), /** What was written there is forgotten. */ Leave(At), Put(At, Value), /** It's as if nobody had set it. */ Usual(At), /** One of several that are beside each other. The keys do something with it, and presses don't. */ Several(At), /** One of a list. */ Pick(At), Add, /** This provider is asked, or one of its models. */ Test(String, Option<String>), Refresh(String), Remove(Gone), Sure, Unsure, /** Everything in this preset, or nothing. */ Every(String), Again(List), Vendors, /** The file with this program's settings. */ File }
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

/// One of this program's own.
pub struct Own { pub page: Topic, pub name: &'static str, pub label: &'static str, pub help: &'static str, /** What it can be, unless it's only on or off. */ pub all: &'static [(&'static str, &'static str)] }
const fn own(page: Topic, name: &'static str, label: &'static str, help: &'static str, all: &'static [(&'static str, &'static str)]) -> Own { Own { page, name, label, help, all } }
/// How much of the ground of menus there is, by its name in the file that's for how all of qingqi looks.
pub const GROUND: &str = "menu-background-opacity";
pub const OWN: [Own; 10] = [
    // In both languages, for somebody who only reads the other one.
    own(Topic::Common, "language", "语言 / Language", "", &[("system", zh!("跟随系统")), ("zh", "中文"), ("en", "English")]),
    own(Topic::Common, "stop-at-start", zh!("停在开头"), zh!("回答超过一屏时停在它的开头。关闭时一直跟到最后一行"), &[]),
    own(Topic::Common, "fold-steps", zh!("收起步骤"), zh!("回答开始以后把步骤收成一行"), &[]),
    own(Topic::Common, "notify", zh!("完成时发通知"), zh!("只在窗口没有焦点时发送"), &[]),
    own(Topic::Look, "colors", zh!("配色"), zh!("跟随系统时使用桌面主题的颜色"), &[("system", zh!("跟随系统")), ("dark", zh!("深色")), ("light", zh!("浅色"))]),
    own(Topic::Look, "radius", zh!("圆角"), zh!("菜单和对话框的圆角，里面的按它计算"), &[("10", zh!("小")), ("16", zh!("默认")), ("20", zh!("大"))]),
    own(Topic::Look, "density", zh!("疏密"), zh!("菜单、按钮和列表每一项的高度"), &[("-4", zh!("紧")), ("0", zh!("默认")), ("4", zh!("松"))]),
    own(Topic::Look, "text-size", zh!("字的大小"), zh!("标题、正文和小字一起改变"), &[("13", zh!("小")), ("14", zh!("默认")), ("15", zh!("大"))]),
    own(Topic::Look, "motion", zh!("动画"), "", &[("0", zh!("关")), ("0.6", zh!("快")), ("1", zh!("默认"))]),
    own(Topic::Look, GROUND, zh!("面板的底"), zh!("菜单后面透出多少。合成器支持模糊时才能看到"), &[("", zh!("跟随系统")), ("0.6", zh!("磨砂")), ("1", zh!("实色"))]),
];
/// Those about git, which the pages for it go by.
pub const GIT: [Own; 2] = [
    own(Topic::Git, "unstaged", zh!("没有暂存时提交"), zh!("提交时一个文件都没有暂存"), &[("ask", zh!("先问")), ("all", zh!("全部暂存"))]),
    own(Topic::Git, "log", zh!("历史"), zh!("显示哪些分支的提交"), &[("all", zh!("全部分支")), ("branch", zh!("当前分支"))]),
];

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
    /** What's written in. */ pub typed: Option<At>, pub edits: HashMap<At, TextEdit>, pub areas: HashMap<At, Area>, pub scroll: Scroll, /** Where the long list on the page begins, and how much of the page is in sight. */ pub top: f32,
    /** What LiteMiyu can do. */ pub can: Value, pub lite: Option<Value>, pub providers: Option<Vec<Provider>>, pub chat: String, pub sight: String, pub catalog: Option<Value>, pub presets: Option<Value>, pub tree: Option<(String, Value)>, pub prompt: Option<(String, bool)>, pub skills: Option<Value>, pub tools: Option<Value>,
    /** What has to be asked, and what was. */ pub wants: Vec<(Ask, &'static str, Value)>, pub asked: HashMap<u64, (Ask, Instant)>, /** What came of it: whether that's good, and what there is to say. */ pub came: Vec<(Ask, bool, String)>,
    pub sure: Option<Sure>, /** The list of a button is open. */ pub picks: Option<At>, /** What's to be added comes with a key, a variable or nothing. */ pub auth: usize, pub api: usize, pub bare: bool,
    /** Something was changed that new sessions go by, or the list of presets. */ pub fresh: bool, pub again: bool, /** What was in a field as it was sent. */ sent: HashMap<At, String>, /** What this program's file for the look of qingqi says of menus. */ pub ground: String,
}

impl Settings {
    pub fn new(can: Value) -> Self { Settings { can, ..Settings::default() } }
    pub fn sub(&self) -> Option<&Sub> { self.subs.last().map(|s| &s.0) }
    /// Whether this can be asked at all. If LiteMiyu's program for its settings is missing, it says so itself when it's asked, and finds it again by then.
    pub fn knows(&self, p: Topic) -> bool {
        let n = |k: &str| self.can[k].as_u64().unwrap_or(0);
        self.can["settingsError"].is_object() || match p { Topic::Common | Topic::Look | Topic::Git => true, Topic::Lite | Topic::Prompt => n("settings") > 0, Topic::Models => n("models") > 1, Topic::Presets => n("presets") > 2, Topic::Skills => n("skills") + n("tools") > 0 }
    }

    // ---------- What's asked ----------

    fn want(&mut self, a: Ask, method: &'static str, v: Value) { self.came.retain(|c| c.0 != a); self.wants.push((a, method, v)); }
    pub fn waits(&self, a: &Ask) -> Option<Instant> { self.asked.values().find(|q| q.0 == *a).map(|q| q.1) }
    pub fn came(&self, a: &Ask) -> Option<(bool, &str)> { self.came.iter().find(|c| c.0 == *a).map(|c| (c.1, c.2.as_str())) }
    /// Reads this from LiteMiyu, if it isn't there yet or is to be read again.
    pub fn read(&mut self, l: List, again: bool) {
        let a = Ask::List(l.clone());
        let there = match &l { List::Lite => self.lite.is_some(), List::Providers => self.providers.is_some(), List::Catalog => self.catalog.is_some(), List::Presets => self.presets.is_some(), List::Tree(p) => self.tree.as_ref().is_some_and(|t| t.0 == *p), List::Prompt => self.prompt.is_some(), List::Skills => self.skills.is_some(), List::Tools => self.tools.is_some() };
        if there && !again || self.waits(&a).is_some() || self.wants.iter().any(|w| w.0 == a) || !again && self.came(&a).is_some() { return; }
        let (m, v) = match &l { List::Lite => ("_litemiyu/settings/list", json!({})), List::Providers => ("_litemiyu/providers/list", json!({})), List::Catalog => ("_litemiyu/providers/catalog", json!({"refresh": again})), List::Presets => ("_litemiyu/presets/list", json!({})), List::Tree(p) => ("_litemiyu/presets/tree", json!({"preset": p})), List::Prompt => ("_litemiyu/prompt/get", json!({})), List::Skills => ("_litemiyu/skills/list", json!({})), List::Tools => ("_litemiyu/tools/list", json!({})) };
        self.want(a, m, v);
    }
    /// What's on a page.
    pub fn read_page(&mut self, p: Topic, again: bool) {
        if !self.knows(p) { return; }
        match p { Topic::Common | Topic::Look | Topic::Git => {} Topic::Lite => self.read(List::Lite, again), Topic::Models => self.read(List::Providers, again), Topic::Presets => { self.read(List::Presets, again); if self.knows(Topic::Lite) { self.read(List::Lite, again); } } Topic::Prompt => self.read(List::Prompt, again), Topic::Skills => for (l, k) in [(List::Skills, "skills"), (List::Tools, "tools")] { if self.can[k].as_u64().is_some() || self.can["settingsError"].is_object() { self.read(l, again); } } }
    }
    /// Has LiteMiyu set this. Nothing here changes before it says so.
    pub fn put(&mut self, at: At, v: Value) {
        if let At::Provider(_, Of::Key) = &at { if let Some(e) = self.edits.get_mut(&at) { *e = TextEdit::default().secure(); } } else if let Some(t) = self.areas.get(&at).map(|a| a.text()).or(self.edits.get(&at).map(|e| e.text.as_str())) { self.sent.insert(at.clone(), t.into()); }
        let of = |o: &Of| match o { Of::Id => "id", Of::Name => "name", Of::Url => "baseUrl", Of::Api => "driver", Of::Key => "key", Of::Env => "keyEnv", Of::Window => "window", Of::Output => "maxOutput", Of::Inputs => "inputs", Of::Effort => "effort", Of::Heat => "temperature", Of::Auth | Of::Base => "" };
        let (m, p) = match &at {
            At::Lite(k) => ("_litemiyu/settings/set", json!({"key": k, "value": v})),
            At::Chat => ("_litemiyu/models/default", json!({"chat": v})),
            At::Sight => ("_litemiyu/models/default", json!({"vision": v})),
            At::Provider(id, o) => ("_litemiyu/providers/update", json!({"id": id, of(o): v})),
            At::Model(p, id, o) => ("_litemiyu/models/update", json!({"provider": p, "model": id, of(o): v})),
            At::Prompt => ("_litemiyu/prompt/set", if v.is_null() { json!({"reset": true}) } else { json!({"text": v}) }),
            At::Preset(id) => ("_litemiyu/presets/rename", json!({"preset": id, "name": v})),
            At::Has(p, f) => ("_litemiyu/presets/set", json!({"preset": p, "feature": f, "on": v})),
            At::Skill(n) => ("_litemiyu/skills/set", json!({"name": n, "on": v})),
            At::Tool(n) => ("_litemiyu/tools/set", json!({"name": n, "on": v})),
            At::Own(_) | At::Git(_) | At::New(_) | At::All | At::Here => return,
        };
        self.want(Ask::Put(at), m, p);
    }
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
            Some(Sub::AddPreset) => { let n = self.new_one(Of::Name); self.want(Ask::Add, "_litemiyu/presets/create", json!({"name": n, "base": if self.bare { "bare" } else { "full" }})); }
            _ => {}
        }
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
        let v = match r { Ok(v) => v, Err(e) => { self.failed(a, e); return true } };
        match a {
            Ask::List(l) => match l {
                List::Lite => self.lite = Some(v),
                List::Providers => { self.providers = Some(v["providers"].as_array().into_iter().flatten().map(Provider::of).collect()); (self.chat, self.sight) = (said(&v["chat"]), said(&v["vision"])); if let Some(b) = v["broken"].as_str() { self.came.push((Ask::List(List::Providers), false, b.into())); } }
                List::Catalog => { if let Some(e) = v["error"].as_str() { self.came.push((Ask::List(List::Catalog), false, e.into())); } self.catalog = Some(v); }
                List::Presets => self.presets = Some(v),
                List::Tree(p) => self.tree = Some((p, v)),
                List::Prompt => self.prompt = Some((str(&v["text"]).into(), v["builtin"] == true)),
                List::Skills => self.skills = Some(v),
                List::Tools => self.tools = Some(v),
            },
            Ask::Put(at) => {
                let was = self.now(&at);
                match &at {
                    At::Lite(k) => {
                        if k == "sessions.default" { (self.fresh, self.again) = (true, true); self.presets = None; }
                        // Everything it says is in that language from now on.
                        if k == "ui.language" { self.again = true; self.read(List::Lite, true); (self.presets, self.tree, self.skills, self.tools, self.providers) = (None, None, None, None, None); self.came.clear(); }
                        self.set_item(v);
                    }
                    At::Chat | At::Sight => { (self.chat, self.sight) = (said(&v["chat"]), said(&v["vision"])); self.fresh = true; }
                    At::Provider(..) | At::Model(..) => { self.set_provider(&v); self.fresh = true; }
                    At::Prompt => self.prompt = Some((str(&v["text"]).into(), v["builtin"] == true)),
                    At::Preset(old) => {
                        let new = str(&v["preset"]["id"]).to_owned();
                        for (s, _) in &mut self.subs { if *s == Sub::Preset(old.clone()) { *s = Sub::Preset(new.clone()); } }
                        self.preset_changed(&v);
                        if let Some((id, t)) = &mut self.tree && id == old { *id = new.clone(); t["preset"] = v["preset"].clone(); }
                        self.edits.remove(&at);
                        if self.typed.as_ref() == Some(&at) { let to = At::Preset(new); self.focus = to.key(); self.edits.insert(to.clone(), TextEdit::new(str(&v["preset"]["name"]))); self.typed = Some(to); }
                        return true;
                    }
                    At::Has(p, _) => { self.tree = Some((p.clone(), v)); self.fresh = true; }
                    At::Skill(n) => if let Some(i) = self.skills.as_mut().and_then(|l| l["skills"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["name"] == **n)) { *i = v["skill"].clone(); },
                    At::Tool(n) => if let Some(i) = self.tools.as_mut().and_then(|l| l["tools"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["name"] == **n)) { *i = v["tool"].clone(); },
                    _ => {}
                }
                if matches!(at, At::Skill(_) | At::Tool(_)) { self.tree = None; }
                self.done(&at, &was);
            }
            Ask::Add => {
                let sub = match self.subs.last().map(|s| s.0.clone()) {
                    Some(Sub::Vendor(_)) => { self.fresh = true; self.subs.clear(); Some(Sub::Provider(self.set_provider(&v))) }
                    Some(Sub::AddModel(p)) => { let id = self.new_one(Of::Id); self.set_provider(&v); self.subs.pop(); Some(Sub::Model(p, id)) }
                    Some(Sub::AddPreset) => { self.preset_changed(&v); self.subs.clear(); Some(Sub::Preset(str(&v["preset"]["id"]).into())) }
                    _ => { self.set_provider(&v); None }
                };
                self.forget_new();
                if let Some(s) = sub { self.open(s); }
            }
            Ask::Refresh(ref id) => {
                self.set_provider(&v);
                let n = self.provider(id).map_or(0, |p| p.models.len());
                let error = v["modelsError"].as_str().map(str::to_owned);
                if error.is_none() { self.came.push((a, true, tr!("取回了 {} 个模型", n))); }
            }
            Ask::Test(..) => self.came.push((a, v["ok"] == true, str(&v["detail"]).into())),
            Ask::Remove(g) => {
                self.fresh = true;
                match g { Gone::Provider(_) => self.read(List::Providers, true), Gone::Model(..) => { self.set_provider(&v); } Gone::Preset(_) => self.preset_changed(&v) }
                self.back();
            }
            Ask::May(p) => { let k = &v["ask"]; self.sure = Some(Sure { title: str(&k["title"]).into(), about: str(&k["text"]).into(), yes: str(&k["choices"][0]).into(), bad: true, then: Then::Gone(Gone::Preset(p)) }); }
            Ask::Every(p) => { self.tree = Some((p, v)); self.fresh = true; }
        }
        true
    }
    fn preset_changed(&mut self, v: &Value) { self.set_item(v["setting"].clone()); self.again = true; self.read(List::Presets, true); }
    /// What went wrong is said beside what it's about.
    fn failed(&mut self, a: Ask, e: Fault) {
        // It was taken back.
        if e.code == -32800 { return; }
        let a = match (&a, str(&e.data["field"])) { (Ask::Add, f) => { let o = match f { "name" => Of::Name, "id" | "model" => Of::Id, "baseUrl" => Of::Url, "key" => Of::Key, "keyEnv" => Of::Env, _ => Of::Auth }; if o == Of::Auth { a } else { Ask::Put(At::New(o)) } } _ => a };
        if let Ask::Put(at @ At::New(_)) = &a { self.go(at.clone()); }
        self.came.retain(|c| c.0 != a);
        self.came.push((a, false, e.text));
    }
    /// LiteMiyu isn't there to be asked.
    pub fn unasked(&mut self, a: Ask) { self.failed(a, Fault { code: 0, text: tr("LiteMiyu 没有在运行").into(), data: Value::Null }); }

    // ---------- Where one is, and what's written there ----------

    /// What's written for something new is only for as long as that page is open.
    fn forget_new(&mut self) { self.edits.retain(|a, _| !matches!(a, At::New(_) | At::Here)); self.came.retain(|c| c.0 != Ask::Add && !matches!(c.0, Ask::Put(At::New(_)))); (self.auth, self.api, self.bare) = (0, 0, false); }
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
    /// To what this was opened from. False if there's nothing.
    pub fn back(&mut self) -> bool { let Some((_, at)) = self.subs.pop() else { return false }; self.forget_new(); self.arrive(at); true }
    pub fn turn(&mut self, p: Topic) {
        if self.page != Some(p) || !self.subs.is_empty() { self.forget_new(); self.subs.clear(); self.arrive(0.0); }
        self.page = Some(p);
        self.edits.remove(&At::All);
        self.read_page(p, false);
    }
    /// How high it is isn't known yet, so what it may be scrolled to isn't either.
    fn arrive(&mut self, at: f32) { self.came.retain(|c| !matches!(c.0, Ask::Test(..) | Ask::Refresh(_))); self.leave(); self.scroll.fit(self.scroll.view, f32::MAX); self.scroll.to(at); }
    /// What's looked for in all of them.
    pub fn sought(&self) -> &str { self.edits.get(&At::All).map_or("", |e| e.text.trim()) }
    /// What's in a field when nobody has written there.
    pub fn now(&self, at: &At) -> String {
        match at {
            At::Lite(k) => self.item(k).map_or(String::new(), |i| said(&i["value"])),
            At::Chat => self.chat.clone(), At::Sight => self.sight.clone(),
            At::Provider(id, o) => self.provider(id).map_or(String::new(), |p| match o { Of::Name => p.name.clone(), Of::Url => p.url.clone(), Of::Api => p.driver.clone(), _ => String::new() }),
            At::Model(p, id, o) => self.provider(p).and_then(|p| p.model(id)).map_or(String::new(), |m| { let v = match o { Of::Window => &m.window, Of::Output => &m.output, Of::Inputs => &m.inputs, Of::Effort => &m.effort, Of::Heat => &m.heat, _ => return String::new() }; if v.own { v.now.to_string() } else { String::new() } }),
            At::Prompt => self.prompt.as_ref().map_or(String::new(), |p| p.0.clone()),
            At::Preset(id) => self.tree.as_ref().filter(|t| t.0 == *id).map_or(String::new(), |t| str(&t.1["preset"]["name"]).into()),
            _ => String::new(),
        }
    }
    /// Something else is written there than what's set.
    pub fn differs(&self, at: &At) -> bool {
        if let Some(a) = self.areas.get(at) { return a.text().trim() != self.now(at).trim(); }
        !matches!(at, At::New(_) | At::All | At::Here) && self.edits.get(at).is_some_and(|e| e.text.trim() != self.now(at).trim())
    }
    /// Something was written and not saved.
    pub fn is_unsaved(&self) -> bool { self.areas.keys().chain(self.edits.keys()).any(|a| self.differs(a)) || self.edits.iter().any(|(a, e)| matches!(a, At::New(_)) && !e.text.trim().is_empty()) }
    /// What's written in a field, as LiteMiyu is to have it.
    pub fn written(&self, at: &At) -> Option<Value> {
        let t = match self.areas.get(at) { Some(a) => a.text().to_owned(), None => self.edits.get(at)?.text.trim().to_owned() };
        let number = match at { At::Lite(k) => self.item(k).is_some_and(|i| i["kind"] == "int"), At::Model(_, _, Of::Heat) => true, _ => false };
        // Without anything in it, it's as if nobody had set it. A preset has to be called something, and LiteMiyu says so.
        if t.trim().is_empty() && !matches!(at, At::Preset(_)) { return Some(Value::Null); }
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
    /// Nobody writes there any more. What isn't saved stays, and is seen to.
    pub fn leave(&mut self) { if let Some(at) = self.typed.take() && !matches!(at, At::New(_) | At::All | At::Here) && !self.differs(&at) { self.edits.remove(&at); } }
    /// The models one can choose for this: what they're called for LiteMiyu, their name, and whose they are.
    pub fn choices(&self, at: &At) -> Vec<(String, String, String)> {
        self.providers.iter().flatten().flat_map(|p| p.models.iter().filter(|m| m.usable && (*at != At::Sight || m.images)).map(|m| (format!("{}/{}", p.id, m.id), m.name.to_string(), p.name.clone()))).collect()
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
    fn a_page_is_read_once_and_only_if_that_can_be_asked() {
        let mut s = all();
        s.turn(Topic::Models); s.turn(Topic::Models);
        assert_eq!(s.wants.len(), 1);
        answer(&mut s, |_, _| Ok(json!({"providers": [relay(&["a/b", "blind"])], "chat": "relay/a/b", "vision": null})));
        assert_eq!((s.called(&s.chat), s.called(""), s.called("@lite"), s.called("relay/gone")), ("a/b".into(), "未设置".into(), "轻量".into(), "relay/gone".into()));
        assert_eq!((s.choices(&At::Chat).len(), s.choices(&At::Sight).len()), (2, 1));
        s.turn(Topic::Skills);
        assert_eq!(s.wants.iter().map(|w| w.1).collect::<Vec<_>>(), ["_litemiyu/skills/list"]);
        let old = Settings::new(json!({"presets": 2}));
        assert!(!old.knows(Topic::Presets) && !old.knows(Topic::Lite) && old.knows(Topic::Look));
        assert!(Settings::new(json!({"settingsError": {"message": "x"}})).knows(Topic::Models));
    }
    #[test]
    fn nothing_changes_before_it_is_said_to_have() {
        let mut s = all();
        let line = |v: i64| json!({"key": "compaction.line", "kind": "int", "value": v, "default": 80, "isDefault": v == 80});
        s.turn(Topic::Lite);
        answer(&mut s, |_, _| Ok(json!({"items": [line(80)]})));
        let at = At::Lite("compaction.line".into());
        write(&mut s, &at, "300");
        assert!(s.differs(&at) && s.is_unsaved());
        let v = s.written(&at).unwrap();
        assert_eq!(v, json!(300));
        s.put(at.clone(), v);
        answer(&mut s, |_, _| Err(fault("value", "应为 0 到 100 的整数")));
        assert_eq!((s.now(&at).as_str(), s.came(&Ask::Put(at.clone()))), ("80", Some((false, "应为 0 到 100 的整数"))));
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
        s.leave();
        assert!(s.is_unsaved(), "what isn't saved is still there");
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
