//! The guide that's there as long as no model can be used: which steps there are, what's written in them, and what's asked of mi. They're those of the guide in mi's own window in the terminal, without what only matters there.
//! It knows nothing of windows. Only a provider that's saved can be tested, so that and its key are saved then, and everything else once the guide is at its end. What's written is kept on disk in between, but never a key.

use std::collections::{BTreeSet, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;

use qingqi::area::Area;
use qingqi::edit::TextEdit;
use qingqi::scroll::Scroll;
use serde_json::{Value, json};

use crate::acp::Fault;
use crate::settings::{APIS, FEW, Model, Provider, said};
use crate::words::{tr, zh};

/// In their order. The first is only there as long as there's no mi.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Step { Install, Model, Prompt, User, Preset, Done }
pub const STEPS: [(Step, &str); 5] = [(Step::Install, zh!("安装 mi")), (Step::Model, zh!("模型")), (Step::Prompt, zh!("AI 提示词")), (Step::User, zh!("用户身份")), (Step::Preset, zh!("选择预设"))];
const ALL: [Step; 6] = [Step::Install, Step::Model, Step::Prompt, Step::User, Step::Preset, Step::Done];
/// Which part of a step is looked at. Only two of them have more than one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View { List, /** All that the catalog has. */ More, Form, /** What the default preset can do. */ Features, /** A new one. */ New }
/// What's written in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum At { Find, Id, Url, Key, Model, Seek, Prompt, User, Reply, About, Called }
impl At { pub fn key(self) -> String { format!("at-guide-{self:?}") } }
/// Which preset new sessions are to have: the one they have, the one with everything, or a new one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick { Usual, Full, New }
const PICKS: [(Pick, &str); 3] = [(Pick::Usual, "usual"), (Pick::Full, "full"), (Pick::New, "new")];

/// What a press does.
#[derive(Clone, PartialEq, Debug)]
pub enum Press { /** From the settings, or to go on with it. */ Open, Shut, Go(Step), Back, Next, Field(At), /** What's looked for there isn't any more. */ Clear(At), Vendor(String), More, Own, Apis, Api(usize), Eye, Test, /** Although that went wrong. */ Keep, Stop, Model(String), Preset(Pick), Features, /** The new preset has this, or not. */ Has(String), Catalog, Copy }

/// Those that are listed: number, name, and the variable that usually has the key, without `_API_KEY`.
const LISTED: [(&str, &str, &str); 17] = [
    ("opencode", "OpenCode Zen", "OPENCODE"), ("opencode-go", "OpenCode Go", "OPENCODE"), ("deepseek", "DeepSeek", "DEEPSEEK"), ("anthropic", "Anthropic", "ANTHROPIC"), ("openai", "OpenAI", "OPENAI"), ("openrouter", "OpenRouter", "OPENROUTER"), ("opendesign", "OpenDesign", "OPENDESIGN"),
    ("moonshotai", zh!("Moonshot 国际版"), "MOONSHOT"), ("moonshotai-cn", zh!("Moonshot 国内版"), "MOONSHOT"), ("zhipuai", zh!("智谱 GLM 国内版"), "ZHIPU"), ("zai", zh!("Z.AI 国际版"), "ZHIPU"), ("alibaba", zh!("通义千问 国际版"), "DASHSCOPE"), ("alibaba-cn", zh!("通义千问 国内版"), "DASHSCOPE"), ("minimax", zh!("MiniMax 国际版"), "MINIMAX"), ("minimax-cn", zh!("MiniMax 国内版"), "MINIMAX"), ("commandcode", "Command Code", "CMD"), ("meta", "Meta", "META_MODEL"),
];
/// What the field for the prompt begins with if there's none yet.
pub const STARTER: &str = "You are a helpful software engineer.\n";
const MOST: usize = 64;

/// One that has models.
#[derive(Clone, PartialEq, Debug)]
pub struct Vendor { pub id: String, pub name: String, /** Variables that usually have its key. */ pub env: Vec<String>, /** Written by the user as a whole. */ pub own: bool }
/// What's known of the one that's looked at.
#[derive(Clone, PartialEq, Debug)]
pub enum Out { No, Failed(String), /** It has so many models. */ Good(usize), /** It was saved all the same. */ Kept }
/// What was asked.
#[derive(Clone, PartialEq, Debug)]
pub enum Ask { Providers, Presets, Tree, Lite, Prompt, Catalog, /** One is to be saved: whether that's possible, what was there before is gone, it's saved, it answers, and what it has. */ Before, Gone, Save, Check, After, /** The model that was named answers. */ Say, /** It's at its end: what there is by now, and one thing after the other. */ End, Write }

#[derive(PartialEq)]
enum Key { Typed(String), Env(String), None }

pub struct Guide {
    /** It was opened from the settings, and there may be all of it already. */ pub again: bool, pub step: Step, /** The last one that was seen. */ pub far: Step, pub view: View,
    pub vendor: Option<Vendor>, /** The model that was chosen, by its name at the provider. */ pub chosen: Option<String>, pub out: Out, pub api: usize, /** The address has to be written although the provider is known. */ pub places: bool, /** So has the name of the model. */ pub names: bool, pub eye: bool, /** It isn't saved as it's written. */ dirty: bool, /** A key was written the last time, and is gone. */ pub lost: bool, /** The one that was there, and is what's written by hand. */ twin: Option<String>,
    pub pick: Pick, /** What the new one doesn't have. */ pub off: BTreeSet<String>, created: Option<String>, /** Providers that weren't there before. */ made: Vec<String>,
    /** When something was written that isn't kept yet. */ pub touched: Option<Instant>,
    /** How high the list of models may be, so that what's said of the chosen one is seen below. */ pub tall: f32,
    pub edits: HashMap<At, TextEdit>, pub areas: HashMap<At, Area>, pub typed: Option<At>, /** What has the keys, and whether that's shown. */ pub focus: String, pub ring: bool, pub seek: bool, pub scroll: Scroll, pub list: Scroll,
    pub providers: Option<Vec<Provider>>, chat: String, /** What that was as this began. */ was: String, /** Providers that aren't from the catalog. */ hand: Vec<String>, /** Models that are used for something else. */ others: Vec<String>, pub presets: Option<Value>, pub tree: Option<Value>, lite: Option<Value>, prompt: Option<(String, bool)>, pub catalog: Option<Value>,
    /** What has to be asked, and what was. */ pub wants: Vec<(Ask, &'static str, Value)>, pub asked: HashMap<u64, (Ask, Instant)>, /** What couldn't be read. */ pub bad: HashMap<&'static str, String>, /** What's wrong with a field. */ pub wrong: Option<(At, String)>, /** Why it can't be brought to its end. */ pub stuck: Option<String>,
    /** It's being tested, or saved without that. */ tests: Option<bool>, /** What's still to be written, and whether anything is. */ todo: VecDeque<(&'static str, Value)>, pub ends: bool, /** All is written. */ pub done: bool, /** Another focus is wanted than before. */ pub moved: bool, /** It goes forth or back. */ pub way: f32, env: fn(&str) -> bool,
}

fn is_set(k: &str) -> bool { std::env::var_os(k).is_some_and(|v| !v.is_empty()) }
fn s(v: &Value) -> &str { v.as_str().unwrap_or_default() }
/// In mi's files, it's within quotes, and nothing else than these is in a key.
fn is_plain(s: &str) -> bool { s.bytes().all(|b| (0x21..0x7f).contains(&b) && !matches!(b, b'"' | b'\\')) }
fn is_variable(s: &str) -> bool { s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') && s.bytes().next().is_some_and(|b| !b.is_ascii_digit()) }
fn is_id(s: &str) -> bool { s.len() <= 32 && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_".contains(&b)) }
fn is_listed(id: &str) -> bool { LISTED.iter().any(|l| l.0 == id) }

impl Guide {
    pub fn new(again: bool) -> Self {
        Guide {
            again, step: Step::Model, far: Step::Model, view: View::List, vendor: None, chosen: None, out: Out::No, api: 0, places: false, names: false, eye: false, dirty: true, lost: false, twin: None, pick: Pick::Full, off: BTreeSet::new(), created: None, made: vec![],
            touched: None, tall: f32::MAX, edits: HashMap::new(), areas: HashMap::new(), typed: None, focus: String::new(), ring: false, seek: false, scroll: Scroll::default(), list: Scroll::default(), providers: None, chat: String::new(), was: String::new(), hand: vec![], others: vec![], presets: None, tree: None, lite: None, prompt: None, catalog: None,
            wants: vec![], asked: HashMap::new(), bad: HashMap::new(), wrong: None, stuck: None, tests: None, todo: VecDeque::new(), ends: false, done: false, moved: true, way: 0.0, env: is_set,
        }
    }
    /// Whether mi can be asked for all that's needed.
    pub fn can(v: &Value) -> bool { let n = |k: &str| v[k].as_u64().unwrap_or(0); n("models") > 1 && n("presets") > 2 && n("settings") > 0 }

    // ---------- What's written ----------

    pub fn text(&self, at: At) -> &str { self.areas.get(&at).map(|a| a.text()).or(self.edits.get(&at).map(|e| e.text.as_str())).unwrap_or_default().trim() }
    pub fn put(&mut self, at: At, s: &str) { if matches!(at, At::Prompt | At::About) { self.areas.entry(at).or_default().set(s); return; } let mut e = Self::empty(at); e.insert(s); self.edits.insert(at, e); }
    fn empty(at: At) -> TextEdit { let e = TextEdit::upto(if at == At::Id { MOST / 2 } else if at == At::Called { MOST } else { 4096 }); if at == At::Key { e.secure() } else { e } }
    /// The keys write there from now on.
    pub fn begin(&mut self, at: At) {
        match at { At::Prompt | At::About => { self.areas.entry(at).or_default(); } _ => { let eye = self.eye; let e = self.edits.entry(at).or_insert_with(|| Self::empty(at)); if at == At::Key { e.secret = !eye; } } }
        (self.typed, self.focus, self.seek) = (Some(at), at.key(), true);
    }
    /// Something else is there than before.
    pub fn wrote(&mut self) {
        self.touched = Some(Instant::now());
        let Some(at) = self.typed else { return };
        if self.wrong.as_ref().is_some_and(|w| w.0 == at) { self.wrong = None; }
        match at {
            At::Id | At::Url | At::Key => self.changed(),
            At::Seek => { self.list.to(0.0); let first = self.found().iter().find(|m| m.usable).map(|m| m.id.to_string()); if self.chosen().is_none_or(|c| !self.found().iter().any(|m| m.id == c.id)) && first.is_some() { self.chosen = first; } }
            // Another model wasn't tested.
            At::Model => if self.names && matches!(self.out, Out::Good(_) | Out::Kept) { (self.out, self.chosen) = (Out::No, None); },
            At::Find => self.scroll.to(0.0),
            _ => {}
        }
    }
    /// What was found out isn't about this. What went wrong stays, and can still be saved.
    fn changed(&mut self) { self.dirty = true; self.lost = false; if !matches!(self.out, Out::Failed(_)) { (self.out, self.chosen) = (Out::No, None); } }
    pub fn set_api(&mut self, n: usize) { if n != self.api { self.api = n; self.changed(); } }

    // ---------- Providers ----------

    /// The variable that has a key for it.
    pub fn found_key(&self, v: &Vendor) -> Option<String> { v.env.iter().find(|k| (self.env)(k)).cloned() }
    fn vendor_of(l: &(&str, &str, &str)) -> Vendor { Vendor { id: l.0.into(), name: l.1.into(), env: vec![format!("{}_API_KEY", l.2)], own: false } }
    /// Those with a key come first.
    fn sorted(&self, mut v: Vec<Vendor>) -> Vec<Vendor> { v.sort_by_key(|v| !self.has_key(v)); v }
    /// Opened again, those that mi has are there as well.
    pub fn has_key(&self, v: &Vendor) -> bool { self.found_key(v).is_some() || self.again && self.provider(&v.id).is_some_and(|p| matches!(p.key.as_str(), "secret" | "env")) }
    pub fn listed(&self) -> Vec<Vendor> {
        let more = self.providers.iter().flatten().filter(|p| self.again && !p.shared && !is_listed(&p.id) && !self.hand.contains(&p.id)).map(|p| Vendor { id: p.id.clone(), name: p.name.clone(), env: vec![], own: false });
        self.sorted(LISTED.iter().map(Self::vendor_of).chain(more).collect())
    }
    /// All of the catalog by what's looked for.
    pub fn catalogued(&self) -> Vec<Vendor> {
        let find = self.text(At::Find).to_lowercase();
        let all = self.catalog.iter().flat_map(|c| ["featured", "all"].map(|k| &c[k])).flat_map(|v| v.as_array().into_iter().flatten());
        let mut v: Vec<Vendor> = vec![];
        for c in all {
            let id = s(&c["id"]);
            let mut o = LISTED.iter().find(|l| l.0 == id).map(Self::vendor_of).unwrap_or_else(|| Vendor { id: id.into(), name: s(&c["name"]).into(), env: vec![], own: false });
            o.env.extend(c["env"].as_array().into_iter().flatten().map(|e| s(e).to_owned()).filter(|e| e.to_uppercase().contains("KEY")));
            if (o.name.to_lowercase().contains(&find) || crate::words::known(&o.name).to_lowercase().contains(&find) || o.id.contains(&find)) && !v.iter().any(|w| w.id == o.id) { v.push(o); }
        }
        self.sorted(v)
    }
    pub fn provider(&self, id: &str) -> Option<&Provider> { self.providers.as_ref()?.iter().find(|p| p.id == id) }
    /// What the one that's looked at is called in mi's files.
    pub fn id(&self) -> String { match &self.vendor { Some(v) if v.own => self.text(At::Id).into(), Some(v) => v.id.clone(), None => String::new() } }
    pub fn now(&self) -> Option<&Provider> { self.provider(&self.id()) }
    /// Whether its address is to be seen: it's the user's own, or from what several programs share.
    pub fn is_placed(&self) -> bool { self.places || self.vendor.as_ref().is_some_and(|v| v.own) || !self.text(At::Url).is_empty() || self.now().is_some_and(|p| p.shared) }
    pub fn has_api(&self) -> bool { self.places || self.vendor.as_ref().is_some_and(|v| v.own) }
    /// Goes to the page of one. What's written there is of this one only.
    pub fn choose(&mut self, v: Vendor) {
        if self.vendor.as_ref() != Some(&v) {
            (self.out, self.chosen, self.places, self.names, self.eye, self.dirty, self.lost, self.wrong, self.twin) = (Out::No, None, false, false, false, true, false, None, None);
            for at in [At::Key, At::Model, At::Seek, At::Url, At::Id] { self.edits.remove(&at); }
            self.vendor = Some(v);
            self.fill();
        }
        self.turn(View::Form, 1.0);
    }
    pub fn own(&mut self) { self.choose(Vendor { id: String::new(), name: String::new(), env: vec![], own: true }); }
    /// Writes what's known of it already.
    fn fill(&mut self) {
        let Some(v) = &self.vendor else { return };
        let p = if v.own { self.providers.iter().flatten().find(|p| !is_listed(&p.id) && self.hand.contains(&p.id)) } else { self.provider(&v.id).filter(|p| p.shared) };
        let Some(p) = p.cloned() else { return };
        if v.own && self.text(At::Id).is_empty() { self.put(At::Id, &p.id); self.twin = Some(p.id.clone()); }
        if self.text(At::Url).is_empty() { self.put(At::Url, &p.url); self.api = APIS.iter().position(|a| a.0 == p.driver).unwrap_or(0); }
    }

    // ---------- Models ----------

    pub fn models(&self) -> &[Model] { self.now().map_or(&[], |p| &p.models) }
    /// They're there to choose from.
    pub fn lists(&self) -> bool { matches!(self.out, Out::Good(_) | Out::Kept) && !self.models().is_empty() && !self.names }
    pub fn is_long(&self) -> bool { self.models().len() > FEW }
    pub fn found(&self) -> Vec<&Model> { let f = self.text(At::Seek).to_lowercase(); self.models().iter().filter(|m| m.id.to_lowercase().contains(&f) || m.name.to_lowercase().contains(&f)).collect() }
    pub fn chosen(&self) -> Option<&Model> { let c = self.chosen.as_ref()?; self.now()?.models.iter().find(|m| *m.id == **c) }
    /// The model that's chosen, as mi has it.
    pub fn full(&self) -> Option<String> { Some(format!("{}/{}", self.id(), self.chosen.as_ref()?)) }
    fn select(&mut self) {
        let old = self.chat.strip_prefix(&format!("{}/", self.id())).map(str::to_owned);
        let has = |c: &String| self.models().iter().any(|m| m.usable && *m.id == **c);
        self.chosen = self.chosen.clone().filter(has).or(old.filter(has)).or_else(|| self.models().iter().find(|m| m.usable).map(|m| m.id.to_string()));
        self.list = Scroll::default();
    }
    /// The one before or after that in what's listed. False at the end of it.
    pub fn next_model(&mut self, by: isize) -> bool {
        let v: Vec<&Model> = self.found().into_iter().filter(|m| m.usable).collect();
        let i = v.iter().position(|m| self.chosen.as_deref() == Some(&*m.id));
        let to = i.map_or(0, |i| i as isize + by);
        let Some(m) = usize::try_from(to).ok().and_then(|i| v.get(i)) else { return false };
        self.chosen = Some(m.id.to_string());
        true
    }
    /// All that there is to do in the step with the model is done.
    pub fn is_ready(&self) -> bool { !self.works() && self.chosen.is_some() && matches!(self.out, Out::Good(_) | Out::Kept) && (self.chosen().is_some() || self.names) }

    // ---------- What's asked ----------

    fn want(&mut self, a: Ask, method: &'static str, v: Value) { self.wants.push((a, method, v)); }
    pub fn since(&self, a: &Ask) -> Option<Instant> { self.asked.values().find(|q| q.0 == *a).map(|q| q.1) }
    fn waits(&self, a: &Ask) -> bool { self.since(a).is_some() || self.wants.iter().any(|w| w.0 == *a) }
    /// What can't be done beside anything else.
    pub fn works(&self) -> bool { self.tests.is_some() || self.ends }
    pub fn is_testing(&self) -> bool { self.tests.is_some() }
    /// Reads what isn't there yet.
    pub fn read(&mut self) {
        for (a, m, v, there) in [(Ask::Providers, "_litemiyu/providers/list", json!({}), self.providers.is_some()), (Ask::Presets, "_litemiyu/presets/list", json!({}), self.presets.is_some()), (Ask::Lite, "_litemiyu/settings/list", json!({}), self.lite.is_some()), (Ask::Prompt, "_litemiyu/prompt/get", json!({}), self.prompt.is_some()), (Ask::Tree, "_litemiyu/presets/tree", json!({"preset": "full"}), self.tree.is_some())] { if !there && !self.waits(&a) { self.want(a, m, v); } }
    }
    pub fn read_catalog(&mut self, again: bool) { if (self.catalog.is_none() || again) && !self.waits(&Ask::Catalog) { self.bad.remove("catalog"); self.want(Ask::Catalog, "_litemiyu/providers/catalog", json!({"refresh": again})); } }
    fn key(&self) -> Key {
        let t = self.text(At::Key);
        if let Some(v) = t.strip_prefix('$') { return Key::Env(v.into()); }
        if !t.is_empty() { return Key::Typed(t.into()); }
        Key::None
    }
    /// What's wrong with what's written, if that can be seen from here.
    fn check(&self, tests: bool) -> Option<(At, String)> {
        let v = self.vendor.as_ref()?;
        let (id, url, key) = (self.id(), self.text(At::Url), self.text(At::Key));
        let no = |at: At, t: &str| Some((at, t.to_owned()));
        if v.own {
            if !is_id(&id) { return no(At::Id, tr("编号只能包含小写字母、数字、- 和 _，以小写字母开头，最长 32 个字符")); }
            if is_listed(&id) || self.twin.as_ref() != Some(&id) && !self.made.contains(&id) && self.provider(&id).is_some_and(|p| !p.shared) { return Some((At::Id, tr!("编号 {} 已存在", id))); }
        }
        if self.is_placed() {
            if url.is_empty() && self.has_api() { return no(At::Url, tr("请填写地址")); }
            if url.contains("${") { return Some((At::Url, tr!("请将地址中的 {} 换成实际的值", "${…}"))); }
            if !url.is_empty() && !(is_plain(url) && ["http://", "https://"].iter().any(|h| url.len() > h.len() && url.starts_with(h))) { return no(At::Url, tr("地址应以 http:// 或 https:// 开头，且只能包含英文字母、数字和英文符号")); }
        }
        if let Some(k) = key.strip_prefix('$') {
            if !is_variable(k) { return no(At::Key, tr("变量名只能包含字母、数字和下划线，不能以数字开头")); }
            if !(self.env)(k) { return Some((At::Key, tr!("未设置环境变量 {}，无法读取密钥", k))); }
        } else if !is_plain(key) { return no(At::Key, tr("密钥只能包含英文字母、数字和英文符号")); }
        if key.is_empty() && !v.own && self.found_key(v).is_none() && self.now().is_none_or(|p| matches!(p.key.as_str(), "" | "missing" | "none")) { return no(At::Key, tr("请填写密钥")); }
        if tests && self.names && self.text(At::Model).is_empty() { return no(At::Model, tr("请填写模型名称")); }
        None
    }
    /// Saves it and tests it, or only saves it.
    pub fn test(&mut self, tests: bool) {
        if self.works() { return; }
        self.stuck = None;
        self.wrong = self.check(tests);
        if let Some((at, _)) = self.wrong { return self.begin(at); }
        // What's saved as it is needn't be saved again.
        if !tests && !self.dirty && self.now().is_some() { return self.keep(); }
        self.tests = Some(tests);
        self.want(Ask::Before, "_litemiyu/providers/list", json!({}));
    }
    /// It's known what's there, and by that how to save this one.
    fn save(&mut self) {
        let Some(v) = self.vendor.clone() else { return };
        let (id, key, had) = (self.id(), self.key(), self.now().cloned());
        let env = self.found_key(&v);
        let url = if self.is_placed() { self.text(At::Url).to_owned() } else { String::new() };
        let driver = APIS[self.api.min(APIS.len() - 1)].0;
        let add = |key: Key, place: Option<(&str, &str)>| {
            let mut o = match place { Some((url, driver)) => json!({"id": id, "baseUrl": url, "driver": driver}), None => json!({"catalog": id}) };
            if place.is_some() && !v.own { o["name"] = crate::words::known(&v.name).into(); }
            match key { Key::Typed(k) => o["key"] = k.into(), Key::Env(k) => o["keyEnv"] = k.into(), Key::None => if let Some(k) = &env { o["keyEnv"] = k.as_str().into(); } }
            if place.is_some() { json!({"custom": o}) } else { o }
        };
        let place = self.has_api().then_some((url.as_str(), driver));
        let Some(p) = had else {
            self.made.push(id.clone());
            let o = add(key, place);
            return self.want(Ask::Save, "_litemiyu/providers/add", o);
        };
        let other = self.is_placed() && !url.is_empty() && (url != p.url || self.has_api() && driver != p.driver);
        let lacks = matches!(p.key.as_str(), "" | "missing") || p.key == "none" && !v.own;
        match key {
            Key::Typed(k) => {
                if p.shared && !self.made.contains(&id) { self.made.push(id.clone()); }
                let mut o = json!({"id": id, "key": k});
                if other { o["baseUrl"] = url.into(); if self.has_api() { o["driver"] = driver.into(); } }
                self.want(Ask::Save, "_litemiyu/providers/update", o);
            }
            // The address that several programs share has to go with it, and only one that's added can have a variable.
            key @ (Key::Env(_) | Key::None) if matches!(key, Key::Env(_)) || lacks && env.is_some() => {
                let at = if url.is_empty() { p.url.clone() } else { url.clone() };
                if p.shared {
                    if !self.made.contains(&id) { self.made.push(id.clone()); }
                    let o = add(key, Some((&at, if self.has_api() { driver } else { &p.driver })));
                    self.want(Ask::Save, "_litemiyu/providers/add", o);
                } else if self.made.contains(&id) {
                    let o = add(key, self.is_placed().then_some((&*at, if self.has_api() { driver } else { &p.driver })));
                    self.todo = [("_litemiyu/providers/add", o)].into();
                    self.want(Ask::Gone, "_litemiyu/providers/remove", json!({"id": id, "forgetKey": true}));
                } else {
                    self.fails(tr("此供应商已保存，不能在这里改用环境变量，请在设置中删除后重新添加").into());
                }
            }
            _ if other => { let mut o = json!({"id": id, "baseUrl": url}); if self.has_api() { o["driver"] = driver.into(); } self.want(Ask::Save, "_litemiyu/providers/update", o); }
            _ => { self.dirty = false; self.saved(None); }
        }
    }
    /// It's saved. What mi says of its models came with that, or has to be asked.
    fn saved(&mut self, said: Option<Option<String>>) {
        self.dirty = false;
        if self.tests == Some(false) { self.tests = None; return self.keep(); }
        let (id, name) = (self.id(), self.text(At::Model).to_owned());
        if self.names && !name.is_empty() { return self.want(Ask::Say, "_litemiyu/providers/test", json!({"id": id, "model": name})); }
        match said {
            None => self.want(Ask::Check, "_litemiyu/providers/test", json!({"id": id})),
            Some(Some(why)) => self.fails(why),
            Some(None) if self.models().is_empty() => self.fails(String::new()),
            Some(None) => self.works_well(),
        }
    }
    fn works_well(&mut self) { self.tests = None; self.out = Out::Good(self.models().len()); self.names = false; self.select(); self.moved = true; }
    fn fails(&mut self, why: String) {
        self.tests = None;
        // Who doesn't tell of its models may have some. A wrong key says nothing about that.
        let own = self.vendor.as_ref().is_some_and(|v| v.own);
        if own && !["HTTP 401", "HTTP 403"].iter().any(|k| why.contains(k)) { self.names = true; }
        self.out = Out::Failed(why);
        self.chosen = None;
        self.moved = true;
    }
    /// It's used although it wasn't tested, or that went wrong.
    fn keep(&mut self) {
        let name = self.text(At::Model).to_owned();
        if self.names && !name.is_empty() { self.chosen = Some(name); self.out = Out::Kept; return self.go(Step::Prompt); }
        if !self.names && !self.models().is_empty() { self.out = Out::Kept; self.select(); self.moved = true; return; }
        if self.names { self.wrong = Some((At::Model, tr("请填写模型名称").into())); }
        self.names = true;
        self.begin(At::Model);
    }
    /// What's tested isn't any more: these needn't be answered.
    pub fn stop(&mut self) -> Vec<u64> {
        let on = |a: &Ask| matches!(a, Ask::Before | Ask::Gone | Ask::Save | Ask::Check | Ask::After | Ask::Say);
        let v: Vec<u64> = self.asked.iter().filter(|q| on(&q.1.0)).map(|q| *q.0).collect();
        self.asked.retain(|_, q| !on(&q.0));
        self.wants.retain(|w| !on(&w.0));
        // Nobody knows how much of it was saved.
        if self.tests.take().is_some() { self.dirty = true; }
        self.todo.clear();
        v
    }

    // ---------- Steps ----------

    pub fn go(&mut self, to: Step) {
        self.way = if to > self.step { 1.0 } else { -1.0 };
        (self.step, self.typed, self.wrong, self.stuck, self.scroll, self.moved) = (to, None, None, None, Scroll::default(), true);
        if to > self.far { self.far = to; }
        self.view = if to == Step::Model && self.vendor.is_some() { View::Form } else { View::List };
        self.eye = false;
    }
    pub fn turn(&mut self, v: View, way: f32) { (self.view, self.way, self.typed, self.wrong, self.scroll, self.moved, self.eye) = (v, way, None, None, Scroll::default(), true, false); }
    /// One can go there at once.
    pub fn reaches(&self, to: Step) -> bool { to != Step::Install && self.step != Step::Install && !self.works() && to <= self.far && (to == Step::Model || self.is_ready()) }
    /// Whether the button for the next step does anything.
    pub fn may_go(&self) -> bool { !self.works() && match self.step { Step::Model => self.view == View::Form && self.is_ready(), Step::Preset => self.view != View::Features, _ => true } }
    pub fn next(&mut self) {
        if !self.may_go() { return; }
        match (self.step, self.view) {
            (Step::Install, _) => {}
            (Step::Model, _) => self.go(Step::Prompt),
            (Step::Prompt, _) => self.go(Step::User),
            (Step::User, _) => self.go(Step::Preset),
            (Step::Preset, View::New) => { let t = self.text(At::Called); let bad = if t.is_empty() { Some(tr("请输入名称")) } else if matches!(t, "full" | "bare") { Some(tr("full 和 bare 是内置预设的名称")) } else if self.created.as_deref() != Some(t) && self.preset_list().any(|p| p["id"] == t || p["name"] == t) { Some(tr("已有同名预设")) } else { None }; if let Some(b) = bad { self.wrong = Some((At::Called, b.into())); self.begin(At::Called); } else { self.pick = Pick::New; self.go(Step::Done); } }
            (Step::Preset, _) if self.pick == Pick::New => self.turn(View::New, 1.0),
            (Step::Preset, _) => self.go(Step::Done),
            (Step::Done, _) => self.end(),
        }
    }
    /// Where the step back leads isn't outside.
    pub fn has_back(&self) -> bool { self.view != View::List || self.step > Step::Model }
    pub fn back(&mut self) {
        match (self.step, self.view) {
            (_, View::More | View::Features) => self.turn(View::List, -1.0),
            (Step::Model, View::Form) => { let more = self.vendor.as_ref().is_some_and(|v| !v.own && !is_listed(&v.id)) && self.catalog.is_some(); self.turn(if more { View::More } else { View::List }, -1.0); }
            (Step::Preset, View::New) => self.turn(View::List, -1.0),
            (Step::Install | Step::Model, _) => {}
            (to, _) => self.go(ALL[ALL.iter().position(|s| *s == to).unwrap_or(1) - 1]),
        }
    }

    // ---------- What mi has already ----------

    fn preset_list(&self) -> impl Iterator<Item = &Value> { self.presets.iter().flat_map(|p| p["presets"].as_array().into_iter().flatten()) }
    /// The preset that new sessions have, and what it's called.
    pub fn usual(&self) -> (&str, &str) { let id = self.presets.as_ref().map_or("full", |p| p["default"].as_str().unwrap_or("full")); (id, self.preset_list().find(|p| p["id"] == id).map_or(id, |p| s(&p["name"]))) }
    /// What the chosen one is called.
    pub fn picked(&self) -> String { match self.pick { Pick::Usual => self.usual().1.into(), Pick::New => self.text(At::Called).into(), Pick::Full => self.preset_list().find(|p| p["id"] == "full").map_or("full", |p| s(&p["name"])).into() } }
    fn value(&self, k: &str) -> String { self.lite.iter().flat_map(|l| l["items"].as_array().into_iter().flatten()).find(|i| i["key"] == k).map_or(String::new(), |i| said(&i["value"])) }
    /// Groups of what a preset can have: what each is called, and its numbers and names.
    pub fn features(&self) -> Vec<(String, Vec<(String, String)>)> {
        let Some(t) = &self.tree else { return vec![] };
        let named = |n: &Value| t["groups"].as_array().into_iter().flatten().find(|g| g["group"] == *n).map_or(said(n), |g| s(&g["title"]).into());
        let mut v: Vec<(String, Vec<(String, String)>)> = vec![];
        for f in t["features"].as_array().into_iter().flatten() {
            let (g, o) = (named(&f["group"]), (s(&f["id"]).to_owned(), s(&f["label"]).to_owned()));
            match v.iter_mut().find(|e| e.0 == g) { Some(e) => e.1.push(o), None => v.push((g, vec![o])) }
        }
        v
    }

    // ---------- The end of it ----------

    /// Has all of it written.
    fn end(&mut self) { (self.ends, self.stuck) = (true, None); self.want(Ask::End, "_litemiyu/providers/list", json!({})); }
    const PROFILE: [(At, &'static str); 3] = [(At::User, "profile.name"), (At::Reply, "profile.preferred_reply_language"), (At::About, "profile.about")];
    /// What isn't yet as it's to be. The model is last: as long as there's none, this isn't at its end, and is gone on with the next time.
    fn plan(&self) -> VecDeque<(&'static str, Value)> {
        let mut v = VecDeque::new();
        let (text, was) = (self.areas.get(&At::Prompt).map_or("", |a| a.text()), self.prompt.as_ref().map_or("", |p| &p.0));
        if text.trim() != was.trim() { v.push_back(("_litemiyu/prompt/set", if text.trim().is_empty() { json!({"reset": true}) } else { json!({"text": text}) })); }
        for (at, k) in Self::PROFILE { let t = self.text(at); if t != self.value(k).trim() { v.push_back(("_litemiyu/settings/set", json!({"key": k, "value": if t.is_empty() { Value::Null } else { t.into() }}))); } }
        let usual = |v: &mut VecDeque<_>, id: &str| if self.usual().0 != id { v.push_back(("_litemiyu/settings/set", json!({"key": "sessions.default", "value": id}))); };
        match self.pick {
            Pick::Usual => {}
            Pick::Full => usual(&mut v, "full"),
            Pick::New => {
                let t = self.text(At::Called);
                if self.created.as_deref() != Some(t) { v.push_back(("_litemiyu/presets/create", json!({"name": t, "base": "full"}))); }
                // What was made before this was tried again may have another set.
                let has = self.features();
                for (f, _) in has.iter().flat_map(|g| &g.1) { let off = self.off.contains(f); if off || self.created.is_some() { v.push_back(("_litemiyu/presets/set", json!({"preset": t, "feature": f, "on": !off}))); } }
                usual(&mut v, t);
            }
        }
        let (id, Some(model), Some(full)) = (self.id(), &self.chosen, self.full()) else { return v };
        if self.chosen().is_none() { v.push_back(("_litemiyu/models/add", json!({"provider": id, "model": model}))); }
        for m in &self.made { let used = self.others.iter().any(|o| o.split_once('/').is_some_and(|o| o.0 == m)); if *m != id && !used && self.provider(m).is_some_and(|p| !p.shared) { v.push_back(("_litemiyu/providers/remove", json!({"id": m, "forgetKey": true}))); } }
        v.push_back(("_litemiyu/models/default", json!({"chat": full})));
        v
    }
    fn write_on(&mut self) { match self.todo.front().cloned() { Some((m, v)) => self.want(Ask::Write, m, v), None => (self.done, self.ends) = (true, false) } }
    fn is_stuck(&mut self, why: String) { self.todo.clear(); (self.ends, self.stuck) = (false, Some(why)); }

    // ---------- What comes of it ----------

    fn take_providers(&mut self, v: &Value) {
        let first = self.providers.is_none();
        self.providers = Some(v["providers"].as_array().into_iter().flatten().map(Provider::of).collect());
        self.chat = said(&v["chat"]);
        self.others = ["vision", "flagship", "normal", "lite"].iter().map(|k| said(&v[*k])).filter(|m| !m.is_empty()).collect();
        self.hand = v["providers"].as_array().into_iter().flatten().filter(|p| p["catalog"].is_null()).map(|p| said(&p["id"])).collect();
        if !first { return; }
        self.was = self.chat.clone();
        self.fill();
        // It was left with a provider that's no longer there, or that has nothing to choose from.
        let there = self.now().is_some();
        if self.out != Out::No {
            self.dirty = !there;
            let n = self.models().len();
            if !there || !self.names && n == 0 { (self.out, self.chosen) = (Out::No, None); } else if !self.names { self.select(); self.out = if self.out == Out::Kept { Out::Kept } else { Out::Good(n) }; }
        }
        if self.step > Step::Model && !self.is_ready() && !self.ends { self.go(Step::Model); self.way = 0.0; }
    }
    fn put_provider(&mut self, v: &Value) { let p = Provider::of(v); let l = self.providers.get_or_insert_default(); match l.iter_mut().find(|o| o.id == p.id) { Some(o) => *o = p, None => l.push(p) } }
    /// Nobody can be asked.
    pub fn unasked(&mut self, a: Ask) { self.failed(a, tr("mi 未运行，无法读取设置。").into(), &Value::Null); }
    fn failed(&mut self, a: Ask, why: String, data: &Value) {
        match a {
            Ask::Providers | Ask::Presets | Ask::Lite | Ask::Prompt | Ask::Tree => { self.bad.insert("lists", why); }
            Ask::Catalog => { self.bad.insert("catalog", why); }
            // The catalog has an address with a part that's different for everybody.
            Ask::Save if data["field"] == "baseUrl" && !self.has_api() => { self.tests = None; self.places = true; self.made.retain(|m| *m != self.vendor.as_ref().map_or("", |v| &v.id)); self.wrong = Some((At::Url, why)); self.begin(At::Url); }
            Ask::Before | Ask::Gone | Ask::Save | Ask::Check | Ask::After | Ask::Say => self.fails(why),
            Ask::End | Ask::Write => self.is_stuck(why),
        }
    }
    /// Takes the answer to what was asked. False if nobody waits for it.
    pub fn take(&mut self, n: u64, r: Result<Value, Fault>) -> bool {
        let Some((a, _)) = self.asked.remove(&n) else { return false };
        let v = match r { Ok(v) => v, Err(e) => { self.failed(a, e.text, &e.data); return true; } };
        match a {
            Ask::Providers => self.take_providers(&v),
            Ask::Presets => { self.presets = Some(v); if self.usual().0 == "full" && self.pick == Pick::Usual { self.pick = Pick::Full; } else if self.again && self.usual().0 != "full" && self.far < Step::Preset { self.pick = Pick::Usual; } }
            Ask::Tree => self.tree = Some(v),
            Ask::Lite => { self.lite = Some(v); for (at, k) in Self::PROFILE { let t = self.value(k); if !t.is_empty() && self.text(at).is_empty() && self.far <= Step::User { self.put(at, &t); } } }
            Ask::Prompt => { let t = s(&v["text"]).to_owned(); if !self.areas.contains_key(&At::Prompt) { self.put(At::Prompt, if t.is_empty() && !self.again { STARTER } else { &t }); } self.prompt = Some((t, v["builtin"] == true)); }
            Ask::Catalog => { if let Some(e) = v["error"].as_str() { self.bad.insert("catalog", e.into()); } self.catalog = Some(v); self.moved |= self.view == View::More; }
            Ask::Before => { self.take_providers(&v); self.save(); }
            Ask::Gone => if let Some((m, v)) = self.todo.pop_front() { self.want(Ask::Save, m, v); },
            Ask::Save => { self.put_provider(&v); self.saved(Some(v["modelsError"].as_str().map(Into::into))); }
            Ask::Check => if v["ok"] == false { self.fails(s(&v["detail"]).into()); } else { self.want(Ask::After, "_litemiyu/providers/list", json!({})); },
            Ask::After => { self.take_providers(&v); if self.models().is_empty() { self.fails(String::new()); } else { self.works_well(); } }
            Ask::Say => if v["ok"] == false { self.fails(s(&v["detail"]).into()); } else { self.tests = None; self.chosen = Some(self.text(At::Model).into()); self.out = Out::Good(self.models().len()); self.go(Step::Prompt); },
            Ask::End => {
                self.take_providers(&v);
                // Somebody else was faster, in another window or in the terminal.
                if !self.again && !self.chat.is_empty() && self.chat != self.was { (self.done, self.ends) = (true, false); return true; }
                if self.now().is_none() { self.is_stuck(tr!("{} 不存在", self.id())); return true; }
                self.todo = self.plan();
                self.write_on();
            }
            Ask::Write => { self.wrote_one(&v); self.write_on(); }
        }
        true
    }
    /// It's known from then on, so that only the rest is written if something goes wrong after that.
    fn wrote_one(&mut self, v: &Value) {
        let Some((m, p)) = self.todo.pop_front() else { return };
        match m.rsplit_once("/").map_or("", |m| m.1) {
            "set" if m.contains("prompt") => self.prompt = Some((said(&p["text"]), false)),
            "set" if p["key"] == "sessions.default" => if let Some(o) = &mut self.presets { o["default"] = p["value"].clone(); },
            "set" if m.contains("settings") => if let Some(i) = self.lite.as_mut().and_then(|l| l["items"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["key"] == p["key"])) { i["value"] = p["value"].clone(); },
            "create" => self.created = Some(said(&p["name"])),
            "add" => self.put_provider(v),
            "remove" => self.made.retain(|m| p["id"] != **m),
            _ => {}
        }
    }

    // ---------- What's kept on disk ----------

    /// All that's written but for the key: of that only whether there was one.
    pub fn draft(&self) -> Value {
        let texts: serde_json::Map<String, Value> = TEXTS.iter().map(|(at, k)| ((*k).to_owned(), self.areas.get(at).map(|a| a.text()).or(self.edits.get(at).map(|e| e.text.as_str())))).filter_map(|(k, t)| Some((k, t?.into()))).collect();
        json!({
            "again": self.again, "step": ALL.iter().position(|s| *s == self.step.max(Step::Model)), "far": ALL.iter().position(|s| *s == self.far), "form": self.view == View::Form, "vendor": self.vendor.as_ref().map(|v| json!({"id": v.id, "name": v.name, "env": v.env, "own": v.own})),
            "chosen": self.chosen, "out": match self.out { Out::Good(_) => "good", Out::Kept => "kept", _ => "" }, "api": self.api, "places": self.places, "names": self.names, "unsaved-key": self.lost || self.dirty && !self.text(At::Key).is_empty(),
            "preset": PICKS.iter().find(|p| p.0 == self.pick).map(|p| p.1), "off": self.off, "created": self.created, "made": if self.again { vec![] } else { self.made.clone() }, "text": texts,
        })
    }
    /// Goes on where that was left. None if it isn't of this kind.
    pub fn resume(v: &Value, again: bool) -> Option<Self> {
        if v["again"].as_bool()? != again { return None; }
        let step = |k: &str| v[k].as_u64().and_then(|n| ALL.get(n as usize)).copied().unwrap_or(Step::Model).max(Step::Model);
        let words = |v: &Value| v.as_array().into_iter().flatten().map(|o| s(o).to_owned()).collect::<Vec<_>>();
        let mut g = Guide { step: step("step"), far: step("far"), chosen: v["chosen"].as_str().map(Into::into), api: v["api"].as_u64().unwrap_or(0) as usize % APIS.len(), places: v["places"] == true, names: v["names"] == true, lost: v["unsaved-key"] == true, off: words(&v["off"]).into_iter().collect(), made: words(&v["made"]), created: v["created"].as_str().map(Into::into), ..Guide::new(again) };
        g.out = match s(&v["out"]) { "good" => Out::Good(0), "kept" => Out::Kept, _ => Out::No };
        g.vendor = v["vendor"]["id"].as_str().map(|id| Vendor { id: id.into(), name: s(&v["vendor"]["name"]).into(), env: words(&v["vendor"]["env"]), own: v["vendor"]["own"] == true });
        g.pick = PICKS.iter().find(|p| v["preset"] == p.1).map_or(Pick::Full, |p| p.0);
        for (at, k) in TEXTS { if let Some(t) = v["text"][k].as_str() { g.put(*at, t); } }
        if g.step == Step::Model && v["form"] == true && g.vendor.is_some() { g.view = View::Form; }
        Some(g)
    }
}
/// What's written and kept, and by which name. A key isn't among them.
const TEXTS: &[(At, &str)] = &[(At::Id, "id"), (At::Url, "url"), (At::Model, "model"), (At::Prompt, "prompt"), (At::User, "name"), (At::Reply, "reply"), (At::About, "about"), (At::Called, "preset")];

fn file() -> PathBuf { crate::own::state().join("guide.json") }
/// What was left the last time.
pub fn load() -> Option<Value> { serde_json::from_slice(&std::fs::read(file()).ok()?).ok() }
pub fn save(v: &Value) -> std::io::Result<()> { save_at(&file(), v) }
/// All at once, and only for the user.
fn save_at(p: &Path, v: &Value) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; }
    let new = p.with_extension(format!("{}.new", std::process::id()));
    let r = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new).and_then(|mut f| std::io::Write::write_all(&mut f, v.to_string().as_bytes())).and_then(|()| std::fs::rename(&new, p));
    r.inspect_err(|_| { std::fs::remove_file(&new).ok(); })
}
pub fn forget() { std::fs::remove_file(file()).ok(); }

#[cfg(test)]
mod tests {
    use super::*;
    const KEY: &str = "sk-none-of-your-business";
    /// What mi would have and say.
    #[derive(Default)]
    struct Mi { chat: String, has: Vec<(String, Value)>, did: Vec<(String, Value)>, /** What the service answers instead of a list. */ why: Option<&'static str>, lists: bool, asks: u64, usual: String }
    impl Mi {
        fn new() -> Self { Mi { lists: true, usual: "full".into(), ..Mi::default() } }
        fn has(&mut self, id: &str, v: Value) { self.has.retain(|h| h.0 != id); self.has.push((id.into(), v)); }
        fn one(&self, id: &str) -> Value {
            let p = &self.has.iter().find(|h| h.0 == id).unwrap().1;
            let models = if self.lists && self.why.is_none() || p["listed"] == true { json!([{"id": "a", "name": "a", "selectable": false}, {"id": "b", "name": "b", "window": {"value": 128000}}, {"id": "c", "name": "c"}]) } else { json!([]) };
            json!({"id": id, "name": p["name"], "catalog": if p["custom"] == true { Value::Null } else { id.into() }, "baseUrl": p["baseUrl"], "driver": "openai-chat", "key": p["how"], "shared": p["shared"] == true, "models": models, "modelsError": self.why})
        }
        fn says(&mut self, m: &str, v: &Value) -> Result<Value, Fault> {
            let (what, v) = (m.trim_start_matches("_litemiyu/"), if v["custom"].is_object() { let mut c = v["custom"].clone(); c["custom"] = true.into(); c } else { v.clone() });
            if !matches!(what, "providers/list" | "providers/catalog" | "presets/list" | "presets/tree" | "settings/list" | "prompt/get" | "providers/test") { self.did.push((what.into(), v.clone())); }
            Ok(match what {
                "providers/list" => json!({"chat": self.chat, "providers": self.has.iter().map(|h| self.one(&h.0)).collect::<Vec<_>>()}),
                "providers/catalog" => json!({"available": true, "featured": [], "all": [{"id": "groq", "name": "Groq", "env": ["GROQ_API_KEY"]}, {"id": "azure", "name": "Azure", "env": ["AZURE_API_KEY"]}]}),
                "providers/add" if v["catalog"] == "azure" => return Err(Fault { code: -32602, text: "地址不完整".into(), data: json!({"field": "baseUrl"}) }),
                "providers/add" | "providers/update" => {
                    let id = said(&if v["id"].is_null() { v["catalog"].clone() } else { v["id"].clone() });
                    let mut p = self.has.iter().find(|h| h.0 == id).map_or(json!({}), |h| h.1.clone());
                    for (k, o) in v.as_object().unwrap() { p[k] = o.clone(); }
                    p["how"] = if !v["key"].is_null() { "secret" } else if !v["keyEnv"].is_null() { "env" } else { p["how"].as_str().unwrap_or("none") }.into();
                    p["shared"] = false.into();
                    self.has(&id, p);
                    self.one(&id)
                }
                "providers/remove" => { self.has.retain(|h| v["id"] != *h.0); json!({}) }
                "providers/test" if v["model"].is_null() => json!({"ok": self.why.is_none(), "detail": self.why}),
                "providers/test" => json!({"ok": v["model"] != "bad", "detail": "HTTP 400"}),
                "presets/list" => json!({"default": self.usual, "presets": [{"id": "full", "name": "全部功能"}, {"id": "bare", "name": "无功能"}, {"id": "mine", "name": "我的"}]}),
                "presets/tree" => json!({"groups": [{"group": "tools", "title": "工具"}], "features": [{"id": "shell", "group": "tools", "label": "命令"}, {"id": "web", "group": "tools", "label": "联网"}]}),
                "settings/list" => json!({"items": [{"key": "profile.name", "value": ""}, {"key": "profile.preferred_reply_language", "value": ""}, {"key": "profile.about", "value": ""}]}),
                "prompt/get" => json!({"text": "", "builtin": true}),
                "models/default" => { self.chat = said(&v["chat"]); json!({}) }
                _ => json!({}),
            })
        }
        /// Answers till nothing more is asked.
        fn goes(&mut self, g: &mut Guide) { while !g.wants.is_empty() { for (a, m, v) in std::mem::take(&mut g.wants) { self.asks += 1; let r = self.says(m, &v); g.asked.insert(self.asks, (a, Instant::now())); assert!(g.take(self.asks, r)); } } }
        fn names(&self) -> Vec<&str> { self.did.iter().map(|d| &*d.0).collect() }
    }
    fn guide(mi: &mut Mi) -> Guide { let mut g = Guide { env: |_| false, ..Guide::new(false) }; g.read(); mi.goes(&mut g); g }
    fn of(id: &str) -> Vendor { LISTED.iter().find(|l| l.0 == id).map(Guide::vendor_of).unwrap() }
    fn with_key(mi: &mut Mi, id: &str) -> Guide { let mut g = guide(mi); g.choose(of(id)); g.put(At::Key, KEY); g.test(true); mi.goes(&mut g); g }
    fn own(mi: &mut Mi, id: &str) -> Guide { let mut g = guide(mi); g.own(); g.put(At::Id, id); g.put(At::Url, "http://127.0.0.1:1/v1"); g.test(true); mi.goes(&mut g); g }

    #[test]
    fn it_goes_from_the_provider_to_the_end_and_the_model_is_written_last() {
        let mut mi = Mi::new();
        let mut g = guide(&mut mi);
        assert_eq!((g.step, g.listed().len(), g.may_go(), g.has_back()), (Step::Model, 17, false, false));
        assert_eq!(g.text(At::Prompt), STARTER.trim());
        g.choose(of("deepseek"));
        g.put(At::Key, KEY);
        g.test(true);
        // Nothing can be done beside that.
        assert!(g.is_testing() && !g.may_go() && !g.reaches(Step::Model));
        mi.goes(&mut g);
        // The first that can be used is chosen.
        assert_eq!((g.out.clone(), g.chosen.as_deref(), g.may_go()), (Out::Good(3), Some("b"), true));
        g.next_model(1);
        assert_eq!(g.chosen.as_deref(), Some("c"));
        for step in [Step::Prompt, Step::User, Step::Preset, Step::Done] { g.next(); assert_eq!(g.step, step); }
        // Until then there's only the provider, which can't be tested otherwise.
        assert_eq!(mi.names(), ["providers/add"]);
        g.put(At::User, "小林");
        g.next();
        assert!(g.works());
        mi.goes(&mut g);
        assert!(g.done);
        assert_eq!(mi.names(), ["providers/add", "prompt/set", "settings/set", "models/default"]);
        assert_eq!(mi.did[3].1, json!({"chat": "deepseek/c"}));
    }
    #[test]
    fn each_step_leads_back_to_the_one_before() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "deepseek");
        for _ in 0..4 { g.next(); }
        for (step, view) in [(Step::Preset, View::List), (Step::User, View::List), (Step::Prompt, View::List), (Step::Model, View::Form), (Step::Model, View::List)] { assert!(g.has_back()); g.back(); assert_eq!((g.step, g.view), (step, view)); }
        assert!(!g.has_back());
        // The way there and what was found is still known, and what was seen can be gone to.
        g.choose(of("deepseek"));
        assert!(g.may_go() && g.reaches(Step::Done) && g.text(At::Key) == KEY);
        // Another one begins anew, and there's nothing further to go to.
        g.choose(of("openai"));
        assert!(!g.may_go() && !g.reaches(Step::User) && g.text(At::Key).is_empty());
    }
    #[test]
    fn a_wrong_key_can_be_written_anew_or_kept() {
        let mut mi = Mi { why: Some("密钥无效：HTTP 401"), ..Mi::new() };
        let mut g = with_key(&mut mi, "deepseek");
        assert_eq!((g.out.clone(), g.may_go(), g.names), (Out::Failed("密钥无效：HTTP 401".into()), false, false));
        // There are none to choose from, so that the name is asked for.
        g.test(false);
        mi.goes(&mut g);
        assert!(g.names && g.typed == Some(At::Model) && !g.may_go() && g.step == Step::Model);
        g.put(At::Model, "m");
        g.test(false);
        mi.goes(&mut g);
        assert_eq!((g.step, g.out.clone(), g.chosen.as_deref()), (Step::Prompt, Out::Kept, Some("m")));
        // It was all right after another key.
        let mut g = with_key(&mut mi, "openai");
        mi.why = None;
        g.put(At::Key, "sk-2"); g.begin(At::Key); g.wrote();
        g.test(true);
        mi.goes(&mut g);
        assert!(g.may_go() && mi.did.last().unwrap().0 == "providers/update");
    }
    #[test]
    fn one_without_a_list_is_asked_about_a_model() {
        let mut mi = Mi { why: Some("HTTP 404: not found"), ..Mi::new() };
        let mut g = own(&mut mi, "mine");
        assert!(g.names && !g.may_go() && matches!(g.out, Out::Failed(_)));
        g.test(true);
        assert_eq!(g.wrong.as_ref().map(|w| w.0), Some(At::Model));
        g.put(At::Model, "bad"); g.test(true); mi.goes(&mut g);
        assert!(g.step == Step::Model && matches!(g.out, Out::Failed(_)));
        g.put(At::Model, "good"); g.test(true); mi.goes(&mut g);
        assert_eq!((g.step, g.full()), (Step::Prompt, Some("mine/good".into())));
        // Another name wasn't tested.
        g.back(); g.begin(At::Model); g.put(At::Model, "other"); g.wrote();
        assert!(!g.may_go());
        g.test(false); mi.goes(&mut g);
        for _ in 0..4 { g.next(); }
        mi.goes(&mut g);
        assert!(g.done && mi.did.iter().any(|d| d.0 == "models/add" && d.1 == json!({"provider": "mine", "model": "other"})));
        // A wrong key says nothing about the list.
        mi.why = Some("HTTP 403");
        assert!(!own(&mut mi, "two").names);
    }
    #[test]
    fn what_is_wrong_is_said_before_mi_is_asked() {
        let mut mi = Mi::new();
        let mut g = guide(&mut mi);
        let mut bad = |g: &mut Guide, v: &[(At, &str)]| { for (at, t) in v { g.put(*at, t); } g.test(true); let w = g.wrong.as_ref().map(|w| w.0); mi.goes(g); w };
        g.choose(of("openai"));
        assert_eq!(bad(&mut g, &[]), Some(At::Key));
        assert_eq!(bad(&mut g, &[(At::Key, "密钥")]), Some(At::Key));
        assert_eq!(bad(&mut g, &[(At::Key, "$1A")]), Some(At::Key));
        assert_eq!(bad(&mut g, &[(At::Key, "$NOT_SET")]), Some(At::Key));
        g.own();
        assert_eq!(bad(&mut g, &[(At::Id, "")]), Some(At::Id));
        assert_eq!(bad(&mut g, &[(At::Id, "Has Space")]), Some(At::Id));
        assert_eq!(bad(&mut g, &[(At::Id, "openai")]), Some(At::Id));
        assert_eq!(bad(&mut g, &[(At::Id, "mine"), (At::Url, "nothing")]), Some(At::Url));
        // It may have no key.
        assert_eq!(bad(&mut g, &[(At::Url, "http://127.0.0.1:1/v1")]), None);
        assert!(g.may_go() && mi.names() == ["providers/add"]);
    }
    #[test]
    fn a_key_in_the_environment_is_used_by_its_name() {
        let mut mi = Mi::new();
        let mut g = guide(&mut mi);
        g.env = |k| k == "OPENAI_API_KEY" || k == "MINE";
        // Who has one is at the top.
        assert_eq!(g.listed()[0].id, "openai");
        g.choose(of("openai")); g.test(true); mi.goes(&mut g);
        assert!(g.may_go());
        assert_eq!(mi.did[0].1, json!({"catalog": "openai", "keyEnv": "OPENAI_API_KEY"}));
        g.choose(of("deepseek")); g.put(At::Key, "$MINE"); g.test(true); mi.goes(&mut g);
        assert_eq!(mi.did[1].1, json!({"catalog": "deepseek", "keyEnv": "MINE"}));
        // What was added here before is added anew, since only that can have a variable.
        g.put(At::Key, "$OPENAI_API_KEY"); g.begin(At::Key); g.wrote(); g.test(true); mi.goes(&mut g);
        assert_eq!(mi.names()[2..], ["providers/remove", "providers/add"]);
    }
    #[test]
    fn a_shared_address_is_there_already_and_stays() {
        let mut mi = Mi::new();
        mi.has("deepseek", json!({"name": "DeepSeek", "baseUrl": "http://here/v1", "shared": true, "how": "missing"}));
        let mut g = guide(&mut mi);
        g.env = |k| k == "MINE";
        g.choose(of("deepseek"));
        assert!(g.is_placed() && g.text(At::Url) == "http://here/v1");
        g.put(At::Key, "$MINE"); g.test(true); mi.goes(&mut g);
        assert!(g.may_go() && g.is_placed());
        assert_eq!(mi.did[0].1["baseUrl"], "http://here/v1");
        g.begin(At::Key); g.wrote(); g.test(true); mi.goes(&mut g);
        assert_eq!(mi.did.last().unwrap().1["baseUrl"], "http://here/v1");
    }
    #[test]
    fn more_are_looked_for_and_some_need_an_address() {
        let mut mi = Mi::new();
        let mut g = guide(&mut mi);
        g.turn(View::More, 1.0); g.read_catalog(false); mi.goes(&mut g);
        g.put(At::Find, "GRO");
        assert_eq!(g.catalogued().iter().map(|v| &*v.id).collect::<Vec<_>>(), ["groq"]);
        g.put(At::Find, "azure");
        let v = g.catalogued()[0].clone();
        g.choose(v); g.put(At::Key, KEY); g.test(true); mi.goes(&mut g);
        assert!(g.places && !g.works() && g.typed == Some(At::Url) && g.made.is_empty());
        g.put(At::Url, "https://mine.azure/v1"); g.test(true); mi.goes(&mut g);
        assert!(g.may_go() && mi.did.last().unwrap().1["baseUrl"] == "https://mine.azure/v1");
        g.back();
        assert_eq!(g.view, View::More);
    }
    #[test]
    fn a_test_is_stopped_and_the_key_is_still_there() {
        let mut mi = Mi::new();
        let mut g = guide(&mut mi);
        g.choose(of("openai")); g.put(At::Key, KEY); g.test(true);
        for (i, (a, _, _)) in std::mem::take(&mut g.wants).into_iter().enumerate() { g.asked.insert(90 + i as u64, (a, Instant::now())); }
        assert_eq!(g.stop(), [90]);
        assert!(!g.works() && g.text(At::Key) == KEY && !g.take(90, Ok(json!({}))) && mi.did.is_empty());
        g.test(true); mi.goes(&mut g);
        assert!(g.may_go());
    }
    #[test]
    fn a_new_preset_is_made_at_the_end() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        for _ in 0..3 { g.next(); }
        g.pick = Pick::New; g.next();
        assert_eq!(g.view, View::New);
        for bad in ["", "bare", "我的", "mine"] { g.put(At::Called, bad); g.next(); assert!(g.step == Step::Preset && g.wrong.is_some(), "{bad}"); }
        g.put(At::Called, "只看"); g.off.insert("shell".into()); g.next();
        assert_eq!((g.step, g.picked()), (Step::Done, "只看".into()));
        g.next(); mi.goes(&mut g);
        assert_eq!(mi.did[2..], [("presets/create".into(), json!({"name": "只看", "base": "full"})), ("presets/set".into(), json!({"preset": "只看", "feature": "shell", "on": false})), ("settings/set".into(), json!({"key": "sessions.default", "value": "只看"})), ("models/default".into(), json!({"chat": "openai/b"}))]);
    }
    #[test]
    fn what_was_only_tried_is_taken_away_again() {
        let mut mi = Mi::new();
        mi.has("old", json!({"name": "Old", "how": "secret"}));
        let mut g = guide(&mut mi);
        for id in ["openai", "deepseek"] { g.choose(of(id)); g.put(At::Key, KEY); g.test(true); mi.goes(&mut g); }
        for _ in 0..5 { g.next(); }
        mi.goes(&mut g);
        assert!(g.done);
        assert_eq!(mi.has.iter().map(|h| &*h.0).collect::<Vec<_>>(), ["old", "deepseek"]);
    }
    #[test]
    fn who_was_faster_is_left_alone() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        for _ in 0..4 { g.next(); }
        mi.chat = "deepseek/b".into();
        let n = mi.did.len();
        g.next(); mi.goes(&mut g);
        assert!(g.done && mi.did.len() == n && mi.chat == "deepseek/b");
    }
    #[test]
    fn it_goes_on_where_it_was_left_but_without_the_key() {
        let mut mi = Mi::new();
        let again = |g: &Guide, mi: &mut Mi| { let d = g.draft(); assert!(!d.to_string().contains(KEY) && Guide::resume(&d, true).is_none()); let mut g = Guide { env: |_| false, ..Guide::resume(&d, false).unwrap() }; g.read(); mi.goes(&mut g); g };
        // Before it was tested: it's to be written once more, and that's said.
        let mut g = guide(&mut mi);
        g.choose(of("openai")); g.put(At::Key, KEY);
        let mut n = again(&g, &mut mi);
        assert!(n.lost && n.view == View::Form && n.vendor == g.vendor && n.text(At::Key).is_empty() && !n.may_go());
        n.begin(At::Key); n.wrote();
        assert!(!n.lost);
        // After that, mi has it.
        let mut g = with_key(&mut mi, "openai");
        g.next_model(1); g.next(); g.put(At::Prompt, "说中文"); g.next(); g.put(At::User, "小林"); g.put(At::About, "一\n二");
        let n = again(&g, &mut mi);
        assert!(!n.lost && n.is_ready());
        assert_eq!((n.step, n.far, n.chosen.as_deref(), n.text(At::Prompt), n.text(At::User), n.text(At::About)), (Step::User, Step::User, Some("c"), "说中文", "小林", "一\n二"));
        g.next(); g.pick = Pick::New; g.next(); g.put(At::Called, "只看"); g.off.insert("web".into()); g.next();
        let mut n = again(&g, &mut mi);
        assert_eq!((n.step, n.picked(), n.off.len()), (Step::Done, "只看".into(), 1));
        n.next(); mi.goes(&mut n);
        assert!(n.done && mi.chat == "openai/c");
        // The provider was taken away since.
        let mut mi = Mi::new();
        assert_eq!(again(&g, &mut mi).step, Step::Model);
        // Anything else isn't gone on with.
        assert!(Guide::resume(&json!({}), false).is_none() && Guide::resume(&json!({"again": false, "step": 99, "api": 99, "off": 3}), false).is_some_and(|g| g.step == Step::Model && g.api == 0));
    }
    #[test]
    fn what_is_kept_is_only_for_the_user() {
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("mi-guide-{}", std::process::id()));
        let f = d.join("in/guide.json");
        let mut mi = Mi::new();
        for g in [{ let mut g = guide(&mut mi); g.choose(of("openai")); g.put(At::Key, KEY); g }, with_key(&mut mi, "openai")] {
            save_at(&f, &g.draft()).unwrap();
            assert!(!std::fs::read_to_string(&f).unwrap().contains(KEY));
            assert_eq!(std::fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(std::fs::read_dir(d.join("in")).unwrap().count(), 1);
        std::fs::remove_dir_all(&d).unwrap();
    }
    #[test]
    fn opened_again_it_has_what_there_is() {
        let mut mi = Mi { chat: "groq/c".into(), usual: "mine".into(), ..Mi::new() };
        mi.has("groq", json!({"name": "Groq", "how": "secret"}));
        let mut g = Guide { env: |_| false, ..Guide::new(true) };
        g.read(); mi.goes(&mut g);
        assert_eq!((g.listed()[0].id.as_str(), g.pick, g.picked()), ("groq", Pick::Usual, "我的".into()));
        let v = g.listed()[0].clone();
        // No key is needed for it, and nothing is saved that's as it was.
        g.choose(v); g.test(true); mi.goes(&mut g);
        assert_eq!((g.chosen.as_deref(), mi.did.len()), (Some("c"), 0));
        for _ in 0..5 { g.next(); }
        mi.goes(&mut g);
        assert!(g.done && mi.names() == ["models/default"] && mi.has.len() == 1);
    }
}
