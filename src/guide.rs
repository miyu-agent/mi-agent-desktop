//! The guide that's there as long as no model can be used: which steps there are, what's written in them, and what's asked of mi. They're those of the guide in mi's own window in the terminal, without what only matters there.
//! It knows nothing of windows. Only a provider that's saved can be tested, so that and its key are saved then, and everything else once the guide is at its end. What the user changed is kept on disk in between, but never a key.
//! Nothing is taken away unless the user says so. Nothing else is ever written, and nothing that became another thing meanwhile: what mi had is remembered with every change, and read once more before that's written.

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
pub enum View { List, /** All that the catalog has. */ More, Form, /** What a preset can do. */ Features, /** A new one. */ New }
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
pub enum Press { /** From the settings, or to go on with it. */ Open, Shut, Go(Step), Back, Next, Field(At), /** What's looked for there isn't any more. */ Clear(At), Vendor(String), More, Own, Apis, Api(usize), Eye, Test, /** Although that went wrong. */ Keep, Stop, Model(String), Preset(Pick), /** What one that's there can do. */ Features(Pick), /** The new preset has this, or not. */ Has(String), Catalog, Copy(/** The way for any system. */ bool), /** One that was added here and isn't used is taken away, with its key. */ Drop(String), /** mi's file with its settings, where it has to be put right. */ File }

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
pub enum Ask { Providers, Presets, Tree, /** What the preset that new sessions have can do. */ UsualTree, Lite, Prompt, Catalog, /** One is to be saved: whether that's possible, it's saved, it answers, and what it has. */ Before, Save, Check, After, /** The model that was named answers. */ Say, /** It's at its end: what there is by now, one list after the other. Then one thing is written after the other. */ End(usize), Write, /** One is to be taken away: whether it's used by now, and it's gone. */ Unused, Dropped }
/// What's read once more before anything is written.
const NOW: [&str; 4] = ["_litemiyu/providers/list", "_litemiyu/presets/list", "_litemiyu/settings/list", "_litemiyu/prompt/get"];
/// What was written about a provider before another one was looked at. Of a key, only that there was one.
struct Put { texts: Vec<(At, String)>, api: usize, places: bool, names: bool, lost: bool }

#[derive(PartialEq)]
enum Key { Typed(String), Env(String), None }

pub struct Guide {
    /** It was opened from the settings, and there may be all of it already. */ pub again: bool, /** The user closed it. */ pub shut: bool, pub step: Step, /** The last one that was seen. */ pub far: Step, pub view: View,
    pub vendor: Option<Vendor>, /** The model that was chosen, by its name at the provider. */ pub chosen: Option<String>, pub out: Out, pub api: usize, /** The address has to be written although the provider is known. */ pub places: bool, /** So has the name of the model. */ pub names: bool, pub eye: bool, /** It isn't saved as it's written. */ dirty: bool, /** A key was written the last time, and is gone. */ pub lost: bool, /** The own one that's written here is there by this name since. */ bound: Option<String>,
    pub pick: Pick, /** What was changed elsewhere meanwhile, and is left like that. */ pub kept: Vec<&'static str>, /** What the new one doesn't have. */ pub off: BTreeSet<String>, /** The new one is there by this name, and lacks these. */ created: Option<String>, lacks: BTreeSet<String>, /** Providers that were added here. */ made: Vec<String>, /** This one is being added, and being taken away. */ adds: Option<String>, drops: Option<String>,
    /** What mi had as this began: what's another thing by now was changed elsewhere. */ seen: HashMap<At, String>, was: Option<String>, had: Option<String>, /** What was written there without the user. */ given: HashMap<At, String>, given_api: usize, puts: HashMap<String, Put>,
    /** All is written, and what was left is still to be read. */ pub told: bool, /** What came of a test is to be seen, or the model that was chosen. */ pub shows: bool, /** Which preset is looked at. */ pub looks: Pick,
    /** When something was written that isn't kept yet, and whether what's kept is of this one. */ pub touched: Option<Instant>, pub on_disk: bool,
    /** How high the list of models may be, so that what's said of the chosen one is seen below. */ pub tall: f32,
    pub edits: HashMap<At, TextEdit>, pub areas: HashMap<At, Area>, pub typed: Option<At>, /** What has the keys, and whether that's shown. */ pub focus: String, pub ring: bool, pub seek: bool, pub scroll: Scroll, pub list: Scroll,
    pub providers: Option<Vec<Provider>>, pub chat: String, /** Providers that aren't from the catalog. */ hand: Vec<String>, /** Models that are used for something else. */ others: Vec<String>, pub presets: Option<Value>, pub tree: Option<Value>, pub usual_tree: Option<Value>, lite: Option<Value>, prompt: Option<(String, bool)>, pub catalog: Option<Value>,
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
            again, shut: false, step: Step::Model, far: Step::Model, view: View::List, vendor: None, chosen: None, out: Out::No, api: 0, places: false, names: false, eye: false, dirty: true, lost: false, bound: None, pick: Pick::Full, kept: vec![], off: BTreeSet::new(), created: None, lacks: BTreeSet::new(), made: vec![], adds: None, drops: None, seen: HashMap::new(), was: None, had: None, given: HashMap::new(), given_api: 0, puts: HashMap::new(), told: false, shows: false, looks: Pick::Full,
            touched: None, on_disk: false, tall: f32::MAX, edits: HashMap::new(), areas: HashMap::new(), typed: None, focus: String::new(), ring: false, seek: false, scroll: Scroll::default(), list: Scroll::default(), providers: None, chat: String::new(), hand: vec![], others: vec![], presets: None, tree: None, usual_tree: None, lite: None, prompt: None, catalog: None,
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
            At::Seek => { self.list.to(0.0); let first = self.found().iter().find(|m| m.usable).map(|m| m.id.to_string()); if self.chosen().is_none_or(|c| !self.found().iter().any(|m| m.id == c.id)) && first.is_some() && self.chat.is_empty() { self.chosen = first; } }
            // Another model wasn't tested.
            At::Model => if self.names && matches!(self.out, Out::Good(_) | Out::Kept) { (self.out, self.chosen) = (Out::No, None); },
            At::Find => self.scroll.to(0.0),
            At::Called => self.wrong = self.name_wrong(),
            _ => {}
        }
    }
    /// What was found out isn't about this. What went wrong stays, and can still be saved.
    fn changed(&mut self) { self.dirty = true; self.lost = false; if !matches!(self.out, Out::Failed(_)) { (self.out, self.chosen) = (Out::No, None); } }
    pub fn set_api(&mut self, n: usize) { if n != self.api && !self.works() { self.api = n; self.changed(); } }

    // ---------- Providers ----------

    /// The variable that has a key for it.
    pub fn found_key(&self, v: &Vendor) -> Option<String> { v.env.iter().find(|k| (self.env)(k)).cloned() }
    fn vendor_of(l: &(&str, &str, &str)) -> Vendor { Vendor { id: l.0.into(), name: l.1.into(), env: vec![format!("{}_API_KEY", l.2)], own: false } }
    /// Those with a key come first.
    fn sorted(&self, mut v: Vec<Vendor>) -> Vec<Vendor> { v.sort_by_key(|v| !self.has_key(v)); v }
    /// Those that mi has are there as well.
    pub fn has_key(&self, v: &Vendor) -> bool { self.found_key(v).is_some() || self.provider(&v.id).is_some_and(|p| matches!(p.key.as_str(), "secret" | "env")) }
    pub fn listed(&self) -> Vec<Vendor> {
        let more = self.providers.iter().flatten().filter(|p| !p.shared && !is_listed(&p.id)).map(|p| Vendor { id: p.id.clone(), name: p.name.clone(), env: vec![], own: false });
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
    pub fn is_placed(&self) -> bool { self.has_api() || !self.text(At::Url).is_empty() || self.now().is_some_and(|p| p.shared) }
    pub fn has_api(&self) -> bool { self.places || self.vendor.as_ref().is_some_and(|v| v.own || self.hand.contains(&v.id) && self.provider(&v.id).is_some_and(|p| !p.shared)) }
    /// Goes to the page of one. What's written there is of this one only, and is there again once one is back.
    pub fn choose(&mut self, v: Vendor) {
        if self.vendor.as_ref() != Some(&v) {
            // What was added is among the others from then on.
            if let Some(old) = self.vendor.take().filter(|o| !o.own || self.bound.is_none()) {
                let texts = [At::Id, At::Url, At::Model].iter().filter_map(|a| Some((*a, self.edits.get(a)?.text.clone()))).collect();
                self.puts.insert(old.id, Put { texts, api: self.api, places: self.places, names: self.names, lost: self.lost || self.dirty && !self.text(At::Key).is_empty() });
            }
            (self.out, self.chosen, self.places, self.names, self.eye, self.dirty, self.lost, self.wrong, self.bound, self.api) = (Out::No, None, false, false, false, true, false, None, None, 0);
            for at in [At::Key, At::Model, At::Seek, At::Url, At::Id] { self.edits.remove(&at); }
            let old = self.puts.remove(&v.id);
            self.vendor = Some(v);
            self.fill();
            if let Some(o) = old {
                for (at, t) in o.texts { self.put(at, &t); }
                (self.api, self.places, self.names, self.lost) = (o.api, o.places, o.names, o.lost);
            }
        }
        self.turn(View::Form, 1.0);
    }
    /// Always another one than those that are there.
    pub fn own(&mut self) { if self.bound.is_some() { self.choose(Vendor { id: String::new(), name: String::new(), env: vec![], own: false }); } self.choose(Vendor { id: String::new(), name: String::new(), env: vec![], own: true }); }
    /// Writes what's known of it already.
    fn fill(&mut self) {
        let was = std::mem::take(&mut self.given).remove(&At::Url);
        let Some(v) = &self.vendor else { return };
        let Some(p) = self.provider(&v.id).filter(|p| !v.own && (p.shared || self.hand.contains(&p.id))).cloned() else { return };
        // It was changed before this was closed, and nobody else did since.
        if was.as_ref() == Some(&p.url) && !self.text(At::Url).is_empty() { return self.is_known(&p); }
        self.take_address(&p);
    }
    /// What mi has is what's written there now.
    fn take_address(&mut self, p: &Provider) { self.put(At::Url, &p.url); self.api = api_of(p); self.is_known(p); }
    fn is_known(&mut self, p: &Provider) { self.given.insert(At::Url, p.url.clone()); self.given_api = api_of(p); }
    /// What mi has of this one. An own one that's only being written has nothing yet, even if there's another by that ID.
    pub fn saved_one(&self) -> Option<&Provider> { self.now().filter(|_| self.bound.is_some() || self.vendor.as_ref().is_some_and(|v| !v.own)) }
    /// The address is another one than mi has.
    fn moves(&self) -> bool { self.is_placed() && self.saved_one().is_some_and(|p| !self.text(At::Url).is_empty() && self.text(At::Url) != p.url) }
    /// What mi has that's gone once this is saved: what the button is called then, and what's said beside it.
    pub fn notice(&self) -> Option<(&'static str, &'static str)> {
        let (k, p) = (self.text(At::Key), self.saved_one().filter(|p| !p.shared && self.dirty)?);
        let key = !k.is_empty() && !k.starts_with('$') && p.key == "secret";
        match (self.moves(), key) {
            (true, true) => Some((tr("替换并测试"), tr("已保存的地址和密钥将被替换，无法恢复"))),
            (true, false) => Some((tr("替换地址并测试"), if self.needs_key() { tr("已保存的地址将被替换，需要重新填写密钥") } else { tr("已保存的地址将被替换") })),
            (false, true) => Some((tr("替换密钥并测试"), tr("已保存的密钥将被替换，无法恢复"))),
            _ => None,
        }
    }
    /// A key that mi has is for where it was written for. mi would send its own to the new address as well, and there'd be none if several programs share it.
    pub fn needs_key(&self) -> bool { self.moves() && self.text(At::Key).is_empty() && self.saved_one().is_some_and(|p| matches!(p.key.as_str(), "secret" | "env")) }
    /// Those that were added here, and that nothing goes by.
    pub fn unused(&self) -> Vec<String> { self.made.iter().filter(|m| !self.uses(m) && !(**m == self.id() && self.is_other() && !self.is_left()) && self.provider(m).is_some_and(|p| !p.shared)).cloned().collect() }
    fn uses(&self, m: &str) -> bool { self.others.iter().chain([&self.chat]).any(|o| o.split_once('/').is_some_and(|o| o.0 == m)) }
    /// Takes one of them away, unless it's used by now.
    pub fn take_away(&mut self, id: &str) { if self.works() { return; } self.bad.remove("drop"); self.drops = Some(id.into()); self.want(Ask::Unused, NOW[0], json!({})); }

    // ---------- What the user changed ----------

    /// What stood there before the user wrote anything.
    fn before(&self, at: At) -> &str { let t = self.seen.get(&at).map_or("", |t| t.trim()); if at == At::Prompt && t.is_empty() && !self.again { STARTER.trim() } else { t } }
    fn is_edited(&self, at: At) -> bool { self.text(at) != self.before(at) }
    /// Another model than before is chosen.
    fn is_other(&self) -> bool { self.chosen.is_some() && self.full() != self.was }
    /// Somebody else has chosen a model since.
    fn is_left(&self) -> bool { self.was.as_ref().is_some_and(|w| *w != self.chat) }
    fn is_picked(&self) -> bool { match self.pick { Pick::Usual => false, Pick::Full => self.had.as_ref().is_some_and(|h| h != "full"), Pick::New => true } }
    /// There's something in it that isn't in mi, or that's to be taken away again.
    pub fn is_touched(&self) -> bool {
        let form = [At::Id, At::Url, At::Model].iter().any(|a| self.text(*a) != self.given.get(a).map_or("", |t| t.trim())) || self.api != self.given_api || self.lost || self.dirty && !self.text(At::Key).is_empty();
        !self.told && (form && self.vendor.is_some() || TEXTS.iter().any(|t| self.seen.contains_key(&t.0) && self.is_edited(t.0)) || self.is_other() || self.is_picked() || !self.off.is_empty() || !self.made.is_empty() || self.created.is_some())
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
    /// The first is only chosen by itself if there's no default yet: another one is only used if the user says so.
    fn select(&mut self) {
        let old = self.chat.strip_prefix(&format!("{}/", self.id())).map(str::to_owned);
        let has = |c: &String| self.models().iter().any(|m| m.usable && *m.id == **c);
        self.chosen = self.chosen.clone().filter(has).or(old.filter(has)).or_else(|| self.models().iter().find(|m| m.usable && self.chat.is_empty()).map(|m| m.id.to_string()));
        (self.list, self.shows) = (Scroll::default(), true);
    }
    /// The one before or after that in what's listed. False at the end of it.
    pub fn next_model(&mut self, by: isize) -> bool {
        let v: Vec<&Model> = self.found().into_iter().filter(|m| m.usable).collect();
        let i = v.iter().position(|m| self.chosen.as_deref() == Some(&*m.id));
        let to = i.map_or(if by < 0 { -1 } else { 0 }, |i| i as isize + by);
        let Some(m) = usize::try_from(to).ok().and_then(|i| v.get(i)) else { return false };
        (self.chosen, self.shows) = (Some(m.id.to_string()), true);
        true
    }
    /// All that there is to do in the step with the model is done.
    pub fn is_ready(&self) -> bool { !self.works() && (self.chosen.is_some() || self.stays()) && matches!(self.out, Out::Good(_) | Out::Kept) && (self.chosen().is_some() || self.names || self.stays()) }
    /// There's a default already, and none was chosen here.
    pub fn stays(&self) -> bool { self.chosen.is_none() && !self.chat.is_empty() && self.lists() }
    /// The model that new sessions will have.
    pub fn default(&self) -> String { if self.told || !self.is_other() { self.chat.clone() } else { self.full().unwrap_or_default() } }

    // ---------- What's asked ----------

    fn want(&mut self, a: Ask, method: &'static str, v: Value) { self.wants.push((a, method, v)); }
    pub fn since(&self, a: &Ask) -> Option<Instant> { self.asked.values().find(|q| q.0 == *a).map(|q| q.1) }
    fn waits(&self, a: &Ask) -> bool { self.since(a).is_some() || self.wants.iter().any(|w| w.0 == *a) }
    /// What can't be done beside anything else.
    pub fn works(&self) -> bool { self.tests.is_some() || self.ends || self.drops.is_some() }
    pub fn drops(&self) -> bool { self.drops.is_some() }
    pub fn is_dropping(&self, id: &str) -> bool { self.drops.as_deref() == Some(id) }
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
    fn check(&self) -> Option<(At, String)> {
        let v = self.vendor.as_ref()?;
        let (id, url, key) = (self.id(), self.text(At::Url), self.text(At::Key));
        let no = |at: At, t: &str| Some((at, t.to_owned()));
        if v.own {
            if !is_id(&id) { return no(At::Id, tr("编号只能包含小写字母、数字、- 和 _，以小写字母开头，最长 32 个字符")); }
            if is_listed(&id) || self.bound.as_ref() != Some(&id) && self.provider(&id).is_some() { return Some((At::Id, tr!("编号 {} 已存在", id))); }
        }
        if self.is_placed() {
            if url.is_empty() && self.has_api() { return no(At::Url, tr("请填写地址")); }
            if url.contains("${") { return Some((At::Url, tr!("请将地址中的 {} 换成实际的值", "${…}"))); }
            if !url.is_empty() && !(is_plain(url) && ["http://", "https://"].iter().any(|h| url.len() > h.len() && url.starts_with(h))) { return no(At::Url, tr("地址应以 http:// 或 https:// 开头，且只能包含英文字母、数字和英文符号")); }
        }
        if self.needs_key() { return no(At::Key, tr("地址已更改，请重新填写密钥")); }
        if let Some(k) = key.strip_prefix('$') {
            if !is_variable(k) { return no(At::Key, tr("变量名只能包含字母、数字和下划线，不能以数字开头")); }
            if !(self.env)(k) { return Some((At::Key, tr!("未设置环境变量 {}，无法读取密钥", k))); }
        } else if !is_plain(key) { return no(At::Key, tr("密钥只能包含英文字母、数字和英文符号")); }
        if key.is_empty() && !v.own && self.found_key(v).is_none() && self.now().is_none_or(|p| matches!(p.key.as_str(), "" | "missing" | "none")) { return no(At::Key, tr("请填写密钥")); }
        None
    }
    /// Saves it and tests it, or only saves it.
    pub fn test(&mut self, tests: bool) {
        if self.works() { return; }
        self.stuck = None;
        self.wrong = self.check();
        if let Some((at, _)) = self.wrong { return self.begin(at); }
        // What's saved as it is needn't be saved again.
        if !tests && !self.dirty && self.now().is_some() { return self.keep(); }
        self.tests = Some(tests);
        self.want(Ask::Before, "_litemiyu/providers/list", json!({}));
    }
    /// It's known what's there now. If that's another thing than was seen before, it isn't written over: that's shown first.
    fn before_save(&mut self, v: &Value) {
        let told = self.notice();
        self.take_providers(v);
        // Nobody knew whether that was still saved.
        if let Some(id) = self.adds.take() && self.bound.is_none() && self.vendor.as_ref().is_some_and(|v| v.own) && self.id() == id && self.provider(&id).is_some_and(|p| p.url == self.text(At::Url)) { self.bound = Some(id); }
        if !self.dirty && self.now().is_some() { return self.save(); }
        let moved = self.has_api().then(|| self.now().cloned()).flatten().filter(|p| !p.shared && self.given.get(&At::Url).is_some_and(|g| *g != p.url || self.given_api != api_of(p)));
        if let Some(p) = moved { self.take_address(&p); (self.tests, self.wrong) = (None, Some((At::Url, tr("已在别处修改，现已更新，请检查后重试").into()))); return self.begin(At::Url); }
        self.wrong = self.check();
        if let Some((at, _)) = self.wrong { self.tests = None; return self.begin(at); }
        if self.notice() != told && self.notice().is_some() { self.tests = None; return; }
        self.save();
    }
    /// By what there is, it's known how to save this one.
    fn save(&mut self) {
        // It's only tested once more.
        if !self.dirty && self.now().is_some() { return self.saved(None); }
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
            self.adds = Some(id.clone());
            let o = add(key, place);
            return self.want(Ask::Save, "_litemiyu/providers/add", o);
        };
        let other = self.is_placed() && !url.is_empty() && (url != p.url || self.has_api() && driver != p.driver);
        let lacks = matches!(p.key.as_str(), "" | "missing") || p.key == "none" && !v.own;
        match key {
            Key::Typed(k) => {
                if p.shared { self.adds = Some(id.clone()); }
                let mut o = json!({"id": id, "key": k});
                if other { o["baseUrl"] = url.into(); if self.has_api() { o["driver"] = driver.into(); } }
                self.want(Ask::Save, "_litemiyu/providers/update", o);
            }
            // The address that several programs share has to go with it, and only one that's added can have a variable.
            key @ (Key::Env(_) | Key::None) if matches!(key, Key::Env(_)) || lacks && env.is_some() => {
                let at = if url.is_empty() { p.url.clone() } else { url.clone() };
                if p.shared {
                    self.adds = Some(id.clone());
                    let o = add(key, Some((&at, if self.has_api() { driver } else { &p.driver })));
                    self.want(Ask::Save, "_litemiyu/providers/add", o);
                } else {
                    self.failing(tr("此供应商已保存，不能在这里改用环境变量，请在设置中删除后重新添加").into());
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
    fn works_well(&mut self) { self.tests = None; (self.out, self.names) = (Out::Good(self.models().len()), false); self.select(); self.moved = true; }
    /// The service doesn't do what it should.
    fn fails(&mut self, why: String) {
        // Who doesn't tell of its models may have some. A wrong key says nothing about that.
        let own = self.vendor.as_ref().is_some_and(|v| v.own);
        if own && !["HTTP 401", "HTTP 403"].iter().any(|k| why.contains(k)) { self.names = true; }
        self.failing(why);
    }
    /// It's mi that doesn't, so that nothing new is known of the service.
    fn failing(&mut self, why: String) { (self.tests, self.out, self.chosen, self.moved, self.shows) = (None, Out::Failed(why), None, true, true); }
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
        let on = |a: &Ask| matches!(a, Ask::Before | Ask::Save | Ask::Check | Ask::After | Ask::Say);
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
        self.bad.remove("drop");
        if to > self.far { self.far = to; }
        self.view = if to == Step::Model && self.vendor.is_some() { View::Form } else { View::List };
        self.hide_key();
    }
    fn hide_key(&mut self) { self.eye = false; if let Some(e) = self.edits.get_mut(&At::Key) { e.secret = true; } }
    pub fn turn(&mut self, v: View, way: f32) { (self.view, self.way, self.typed, self.wrong, self.scroll, self.moved) = (v, way, None, None, Scroll::default(), true); self.hide_key(); if v == View::New { self.wrong = self.name_wrong(); } }
    /// One can go there at once.
    pub fn reaches(&self, to: Step) -> bool { to != Step::Install && self.step != Step::Install && !self.works() && !self.told && to <= self.far && (to == Step::Model || self.is_ready()) }
    /// Whether the button for the next step does anything.
    pub fn may_go(&self) -> bool { !self.works() && match self.step { Step::Model => self.view == View::Form && self.is_ready(), Step::Preset => self.view == View::List || self.view == View::New && self.name_wrong().is_none(), _ => true } }
    pub fn next(&mut self) {
        if !self.may_go() { return; }
        match (self.step, self.view) {
            (Step::Install, _) => {}
            (Step::Model, _) => self.go(Step::Prompt),
            (Step::Prompt, _) => self.go(Step::User),
            (Step::User, _) => self.go(Step::Preset),
            (Step::Preset, View::New) if self.text(At::Called).is_empty() => { self.wrong = Some((At::Called, tr("请输入名称").into())); self.begin(At::Called); }
            (Step::Preset, View::New) => { self.pick = Pick::New; self.go(Step::Done); }
            (Step::Preset, _) if self.pick == Pick::New => self.turn(View::New, 1.0),
            (Step::Preset, _) => self.go(Step::Done),
            (Step::Done, _) if self.told => self.done = true,
            (Step::Done, _) => self.end(),
        }
    }
    /// What mi would say of the name of the new preset. That it's empty is said once it's gone on with.
    fn name_wrong(&self) -> Option<(At, String)> {
        let t = self.text(At::Called);
        let bad = if t.is_empty() { return None } else if matches!(t, "full" | "bare") { tr("full 和 bare 是内置预设的名称") } else if t.chars().count() > 32 || t.starts_with('-') || t.contains(|c: char| c == '.' || c.is_whitespace() || c.is_control()) { tr("最多 32 个字符，不能有空格、句点，不能以 - 开头") } else if t.contains('\'') && t.contains('"') { tr("不能同时包含单引号和双引号") } else if self.created.as_deref() != Some(t) && self.preset_list().any(|p| p["id"] == t || p["name"] == t) { tr("已有同名预设") } else { return None };
        Some((At::Called, bad.into()))
    }
    /// Where the step back leads isn't outside.
    pub fn has_back(&self) -> bool { !self.told && (self.view != View::List || self.step > Step::Model) }
    pub fn back(&mut self) {
        if self.told { return; }
        match (self.step, self.view) {
            (_, View::More | View::Features) => self.turn(View::List, -1.0),
            (Step::Model, View::Form) => { let more = self.vendor.as_ref().is_some_and(|v| !v.own && !is_listed(&v.id) && self.catalog.iter().flat_map(|c| [&c["featured"], &c["all"]]).flat_map(|l| l.as_array().into_iter().flatten()).any(|c| c["id"] == *v.id)); self.turn(if more { View::More } else { View::List }, -1.0); }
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
    pub fn picked(&self) -> String { match self.pick { _ if self.told => self.usual().1.into(), Pick::Usual => self.usual().1.into(), Pick::New => self.text(At::Called).into(), Pick::Full => self.preset_list().find(|p| p["id"] == "full").map_or("full", |p| s(&p["name"])).into() } }
    fn value(&self, k: &str) -> String { self.lite.iter().flat_map(|l| l["items"].as_array().into_iter().flatten()).find(|i| i["key"] == k).map_or(String::new(), |i| said(&i["value"])) }
    /// Groups of what a preset can have, or of what this one has: what each is called, and its numbers and names.
    pub fn features(&self, of: Pick) -> Vec<(String, Vec<(String, String)>)> {
        let Some(t) = (if of == Pick::Usual { &self.usual_tree } else { &self.tree }) else { return vec![] };
        let named = |n: &Value| t["groups"].as_array().into_iter().flatten().find(|g| g["group"] == *n).map_or(said(n), |g| s(&g["title"]).into());
        let mut v: Vec<(String, Vec<(String, String)>)> = vec![];
        for f in t["features"].as_array().into_iter().flatten().filter(|f| of == Pick::New || f["on"] != false) {
            let (g, o) = (named(&f["group"]), (s(&f["id"]).to_owned(), s(&f["label"]).to_owned()));
            match v.iter_mut().find(|e| e.0 == g) { Some(e) => e.1.push(o), None => v.push((g, vec![o])) }
        }
        v
    }

    // ---------- The end of it ----------

    /// Has all of it written, by what there is then.
    fn end(&mut self) { (self.ends, self.stuck) = (true, None); self.want(Ask::End(0), NOW[0], json!({})); }
    const PROFILE: [(At, &'static str); 3] = [(At::User, "profile.name"), (At::Reply, "profile.preferred_reply_language"), (At::About, "profile.about")];
    const CHANGED: [(At, &'static str); 4] = [(At::Prompt, zh!("AI 提示词")), (At::User, zh!("用户名称")), (At::Reply, zh!("期望回复语言")), (At::About, zh!("具体描述"))];
    /// What mi has of it right now.
    fn current(&self, at: At) -> String { if at == At::Prompt { self.prompt.as_ref().map_or(String::new(), |p| p.0.clone()) } else { Self::PROFILE.iter().find(|p| p.0 == at).map_or(String::new(), |p| self.value(p.1)) } }
    /// What isn't yet as it's to be, and what's left since somebody else changed it. The model is last: as long as there's none, this isn't at its end, and is gone on with the next time.
    fn plan(&self) -> (VecDeque<(&'static str, Value)>, Vec<&'static str>) {
        let (mut v, mut kept) = (VecDeque::new(), vec![]);
        for (at, name) in Self::CHANGED {
            let (t, now) = (self.text(at), self.current(at));
            // What's offered as the first prompt is gone by if it was let stand, and there's still none.
            let first = at == At::Prompt && !self.again && !t.is_empty() && self.before(at) == STARTER.trim() && now.is_empty();
            if t == now.trim() || !self.is_edited(at) && !first { continue; }
            if self.seen.get(&at).is_some_and(|s| s.trim() != now.trim()) { kept.push(name); continue; }
            v.push_back(match Self::PROFILE.iter().find(|p| p.0 == at) {
                Some((_, k)) => ("_litemiyu/settings/set", json!({"key": k, "value": if t.is_empty() { Value::Null } else { t.into() }})),
                None => ("_litemiyu/prompt/set", if t.is_empty() { json!({"reset": true}) } else { json!({"text": self.areas.get(&at).map_or("", |a| a.text())}) }),
            });
        }
        let to = match self.pick { Pick::Usual => None, Pick::Full => Some("full"), Pick::New => Some(self.text(At::Called)) };
        if self.pick == Pick::New {
            let t = self.text(At::Called);
            match self.created.as_deref().filter(|c| self.preset_list().any(|p| p["id"] == **c)) {
                Some(c) if c == t => {}
                Some(c) => v.push_back(("_litemiyu/presets/rename", json!({"preset": c, "name": t}))),
                None => v.push_back(("_litemiyu/presets/create", json!({"name": t, "base": "full"}))),
            }
            for (f, _) in self.features(Pick::New).iter().flat_map(|g| &g.1) { let off = self.off.contains(f); if off != self.lacks.contains(f) { v.push_back(("_litemiyu/presets/set", json!({"preset": t, "feature": f, "on": !off}))); } }
        }
        let usual = self.usual().0;
        if let Some(to) = to.filter(|t| *t != usual && self.is_picked()) { if self.had.as_deref() == Some(usual) { v.push_back(("_litemiyu/settings/set", json!({"key": "sessions.default", "value": to}))); } else { kept.push(zh!("默认预设")); } }
        let (id, Some(model), Some(full)) = (self.id(), &self.chosen, self.full()) else { return (v, kept) };
        if full == self.chat || !self.is_other() { return (v, kept); }
        if self.is_left() { kept.push(zh!("默认模型")); return (v, kept); }
        if self.chosen().is_none() { v.push_back(("_litemiyu/models/add", json!({"provider": id, "model": model}))); }
        v.push_back(("_litemiyu/models/default", json!({"chat": full})));
        (v, kept)
    }
    fn begin_writing(&mut self) { (self.todo, self.kept) = self.plan(); self.write_on(); }
    fn write_on(&mut self) { match self.todo.front().cloned() { Some((m, v)) => self.want(Ask::Write, m, v), None => (self.done, self.told, self.ends, self.moved) = (self.kept.is_empty(), !self.kept.is_empty(), false, true) } }
    fn is_stuck(&mut self, why: String) { self.todo.clear(); (self.ends, self.stuck) = (false, Some(why)); }

    // ---------- What comes of it ----------

    fn take_providers(&mut self, v: &Value) {
        let first = self.providers.is_none();
        self.providers = Some(v["providers"].as_array().into_iter().flatten().map(Provider::of).collect());
        self.chat = said(&v["chat"]);
        self.others = ["vision", "flagship", "normal", "lite"].iter().map(|k| said(&v[*k])).filter(|m| !m.is_empty()).collect();
        self.hand = v["providers"].as_array().into_iter().flatten().filter(|p| p["catalog"].is_null()).map(|p| said(&p["id"])).collect();
        if !first { return; }
        if self.was.is_none() { self.was = Some(self.chat.clone()); }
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
    /// What was written is there now.
    fn added(&mut self) {
        let Some(p) = self.now().cloned() else { return };
        if let Some(id) = self.adds.take() { if self.vendor.as_ref().is_some_and(|v| v.own) { self.bound = Some(id.clone()); } if !self.made.contains(&id) { self.made.push(id); } }
        if self.has_api() { self.is_known(&p); }
    }
    fn put_provider(&mut self, v: &Value) { let p = Provider::of(v); if v["catalog"].is_null() && !self.hand.contains(&p.id) { self.hand.push(p.id.clone()); } let l = self.providers.get_or_insert_default(); match l.iter_mut().find(|o| o.id == p.id) { Some(o) => *o = p, None => l.push(p) } }
    /// Nobody can be asked.
    pub fn unasked(&mut self, a: Ask) { self.failed(a, tr("mi 未运行，无法读取设置。").into(), &Value::Null); }
    /// The first time, what mi has is written there, unless there's something already.
    fn came(&mut self, at: At) { if self.seen.contains_key(&at) { return; } self.seen.insert(at, self.current(at)); if self.text(at).is_empty() { let t = if at == At::Prompt && self.before(at) == STARTER.trim() && self.current(at).is_empty() { STARTER.to_owned() } else { self.current(at) }; if at == At::Prompt || !t.is_empty() { self.put(at, &t); } } }
    fn failed(&mut self, a: Ask, why: String, data: &Value) {
        match a {
            Ask::Providers | Ask::Presets | Ask::Lite | Ask::Prompt | Ask::Tree | Ask::UsualTree => { self.bad.insert("lists", why); }
            Ask::Catalog => { self.bad.insert("catalog", why); }
            // The catalog has an address with a part that's different for everybody.
            Ask::Save if data["field"] == "baseUrl" && !self.has_api() => { self.tests = None; self.places = true; self.adds = None; self.wrong = Some((At::Url, why)); self.begin(At::Url); }
            Ask::Before | Ask::Save | Ask::Check | Ask::After | Ask::Say => self.failing(why),
            Ask::End(_) | Ask::Write => self.is_stuck(why),
            Ask::Unused | Ask::Dropped => { self.drops = None; self.bad.insert("drop", tr!("无法删除：{}", why)); }
        }
    }
    /// Takes the answer to what was asked. False if nobody waits for it.
    pub fn take(&mut self, n: u64, r: Result<Value, Fault>) -> bool {
        let Some((a, _)) = self.asked.remove(&n) else { return false };
        let v = match r { Ok(v) => v, Err(e) => { self.failed(a, e.text, &e.data); return true; } };
        match a {
            Ask::Providers => self.take_providers(&v),
            Ask::Presets => {
                self.presets = Some(v);
                let usual = self.usual().0.to_owned();
                // What's offered first goes by what there is, unless the user picked something.
                if self.had.is_none() { if self.pick != Pick::New { self.pick = if usual == "full" { Pick::Full } else { Pick::Usual }; } self.had = Some(usual.clone()); }
                if usual != "full" { self.want(Ask::UsualTree, "_litemiyu/presets/tree", json!({"preset": usual})); }
            }
            Ask::UsualTree => self.usual_tree = Some(v),
            Ask::Tree => self.tree = Some(v),
            Ask::Lite => { self.lite = Some(v); for (at, _) in Self::PROFILE { self.came(at); } }
            Ask::Prompt => { self.prompt = Some((s(&v["text"]).to_owned(), v["builtin"] == true)); self.came(At::Prompt); }
            Ask::Catalog => { if let Some(e) = v["error"].as_str() { self.bad.insert("catalog", e.into()); } self.catalog = Some(v); self.moved |= self.view == View::More; }
            Ask::Before => self.before_save(&v),
            Ask::Save => { self.put_provider(&v); self.added(); self.saved(Some(v["modelsError"].as_str().map(Into::into))); }
            Ask::Check => if v["ok"] == false { self.fails(s(&v["detail"]).into()); } else { self.want(Ask::After, "_litemiyu/providers/list", json!({})); },
            Ask::After => { self.take_providers(&v); if self.models().is_empty() { self.fails(String::new()); } else { self.works_well(); } }
            Ask::Say => if v["ok"] == false { self.fails(s(&v["detail"]).into()); } else { self.tests = None; self.chosen = Some(self.text(At::Model).into()); self.out = Out::Good(self.models().len()); self.go(Step::Prompt); },
            Ask::End(n) => {
                match n { 0 => self.take_providers(&v), 1 => self.presets = Some(v), 2 => self.lite = Some(v), _ => self.prompt = Some((s(&v["text"]).to_owned(), v["builtin"] == true)) }
                if let Some(m) = NOW.get(n + 1) { self.want(Ask::End(n + 1), m, json!({})); return true; }
                // Where a model was chosen elsewhere, this one isn't needed.
                if self.is_other() && self.now().is_none() && !self.is_left() { self.is_stuck(tr!("{} 不存在", self.id())); return true; }
                self.begin_writing();
            }
            Ask::Unused => { self.take_providers(&v); match self.drops.clone().filter(|d| self.unused().contains(d)) { Some(d) => self.want(Ask::Dropped, "_litemiyu/providers/remove", json!({"id": d, "forgetKey": true})), None => if let Some(d) = self.drops.take().filter(|d| self.uses(d)) { self.bad.insert("drop", tr!("{} 正在使用，未删除", d)); } } }
            Ask::Dropped => if let Some(d) = self.drops.take() { self.made.retain(|m| *m != d); if let Some(l) = &mut self.providers { l.retain(|p| p.id != d); } }
            Ask::Write => { self.wrote_one(&v); self.write_on(); }
        }
        true
    }
    /// It's known from then on, so that only the rest is written if something goes wrong after that.
    fn wrote_one(&mut self, v: &Value) {
        let Some((m, p)) = self.todo.pop_front() else { return };
        match m.rsplit_once("/").map_or("", |m| m.1) {
            "set" if m.contains("prompt") => { let t = said(&p["text"]); self.seen.insert(At::Prompt, t.clone()); self.prompt = Some((t, false)); }
            "set" if p["key"] == "sessions.default" => { self.had = Some(said(&p["value"])); if let Some(o) = &mut self.presets { o["default"] = p["value"].clone(); } }
            "set" if m.contains("presets") => { let f = said(&p["feature"]); if p["on"] == false { self.lacks.insert(f); } else { self.lacks.remove(&f); } }
            "set" if m.contains("settings") => {
                if let Some((at, _)) = Self::PROFILE.iter().find(|o| p["key"] == o.1) { self.seen.insert(*at, said(&p["value"])); }
                if let Some(i) = self.lite.as_mut().and_then(|l| l["items"].as_array_mut()).and_then(|l| l.iter_mut().find(|i| i["key"] == p["key"])) { i["value"] = p["value"].clone(); }
            }
            "create" => (self.created, self.lacks) = (Some(said(&p["name"])), BTreeSet::new()),
            "rename" => {
                let new = said(&p["name"]);
                // It's still what new sessions have, by its new name.
                if p["preset"] == self.usual().0 { if let Some(o) = &mut self.presets { o["default"] = p["name"].clone(); } if p["preset"] == self.had.as_deref().unwrap_or_default() { self.had = Some(new.clone()); } }
                self.created = Some(new);
            }
            "default" => self.chat = said(&p["chat"]),
            "add" => self.put_provider(v),
            _ => {}
        }
    }

    // ---------- What's kept on disk ----------

    /// All that was changed, and what mi had instead. Of a key only whether there was one.
    pub fn draft(&self) -> Value {
        let text = |at: At| self.areas.get(&at).map(|a| a.text()).or(self.edits.get(&at).map(|e| e.text.as_str()));
        let texts: serde_json::Map<String, Value> = TEXTS.iter().filter_map(|(at, k)| {
            let t = text(*at).unwrap_or_default();
            if *at == At::Url && self.given.get(at).is_some_and(|g| g == t) { return None; }
            let v = if !Self::CHANGED.iter().any(|c| c.0 == *at) { t.into() } else if self.seen.contains_key(at) && !self.is_edited(*at) { return None } else { json!({"now": t, "was": self.seen.get(at)}) };
            Some(((*k).to_owned(), v))
        }).collect();
        json!({
            "again": self.again, "shut": self.shut, "step": ALL.iter().position(|s| *s == self.step.max(Step::Model)), "far": ALL.iter().position(|s| *s == self.far), "form": self.view == View::Form, "vendor": self.vendor.as_ref().map(|v| match &self.bound { Some(id) => json!({"id": id, "name": id, "env": [], "own": false}), None => json!({"id": v.id, "name": v.name, "env": v.env, "own": v.own}) }), "address": self.given.get(&At::Url),
            "chosen": self.chosen, "was": self.was.as_ref().filter(|_| self.chosen.is_some()), "out": match self.out { Out::Good(_) => "good", Out::Kept => "kept", _ => "" }, "api": self.api, "places": self.places, "names": self.names, "unsaved-key": self.lost || self.dirty && !self.text(At::Key).is_empty(),
            "preset": self.is_picked().then(|| PICKS.iter().find(|p| p.0 == self.pick).map(|p| p.1)), "usual": self.had.as_ref().filter(|_| self.is_picked()), "off": self.off, "created": self.created, "lacks": self.lacks, "made": self.made, "text": texts,
        })
    }
    /// Goes on where that was left. None if it isn't of this kind.
    /// The first run was broken off. If the user closed it, it waits until it's asked for.
    pub fn goes_on(v: &Value) -> bool { v["shut"] != true && Self::resume(v, false).is_some() }
    /// What's left of the one before. The first run can be gone on with even if there's a default by now.
    pub fn left(v: &Value, bare: bool) -> Option<Self> { Self::resume(v, false).or_else(|| if bare { None } else { Self::resume(v, true) }) }
    pub fn resume(v: &Value, again: bool) -> Option<Self> {
        if v["again"].as_bool()? != again { return None; }
        let step = |k: &str| v[k].as_u64().and_then(|n| ALL.get(n as usize)).copied().unwrap_or(Step::Model).max(Step::Model);
        let words = |v: &Value| v.as_array().into_iter().flatten().map(|o| s(o).to_owned()).collect::<Vec<_>>();
        let mut g = Guide { step: step("step"), far: step("far"), chosen: v["chosen"].as_str().map(Into::into), api: v["api"].as_u64().unwrap_or(0) as usize % APIS.len(), places: v["places"] == true, names: v["names"] == true, lost: v["unsaved-key"] == true, off: words(&v["off"]).into_iter().collect(), made: words(&v["made"]), created: v["created"].as_str().map(Into::into), lacks: words(&v["lacks"]).into_iter().collect(), was: v["was"].as_str().map(Into::into), had: v["usual"].as_str().map(Into::into), ..Guide::new(again) };
        g.out = match s(&v["out"]) { "good" => Out::Good(0), "kept" => Out::Kept, _ => Out::No };
        g.vendor = v["vendor"]["id"].as_str().map(|id| Vendor { id: id.into(), name: s(&v["vendor"]["name"]).into(), env: words(&v["vendor"]["env"]), own: v["vendor"]["own"] == true });
        g.pick = PICKS.iter().find(|p| v["preset"] == p.1).map_or(Pick::Full, |p| p.0);
        for (at, k) in TEXTS {
            let t = &v["text"][k];
            if Self::CHANGED.iter().any(|c| c.0 == *at) { let Some(now) = t["now"].as_str() else { continue }; g.put(*at, now); if let Some(was) = t["was"].as_str() { g.seen.insert(*at, was.into()); } } else if let Some(t) = t.as_str().filter(|t| !t.is_empty()) { g.put(*at, t); }
        }
        if let Some(t) = v["address"].as_str() { g.given.insert(At::Url, t.into()); }
        if g.step == Step::Model && v["form"] == true && g.vendor.is_some() { g.view = View::Form; }
        Some(g)
    }
}
fn api_of(p: &Provider) -> usize { APIS.iter().position(|a| a.0 == p.driver).unwrap_or(0) }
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
    struct Mi { chat: String, has: Vec<(String, Value)>, did: Vec<(String, Value)>, /** What the service answers instead of a list. */ why: Option<&'static str>, lists: bool, asks: u64, usual: String, set: std::collections::BTreeMap<String, String>, prompt: String, presets: Vec<String>, /** This can't be written. */ no: &'static str }
    impl Mi {
        fn new() -> Self { Mi { lists: true, usual: "full".into(), presets: ["full", "bare", "mine"].map(Into::into).into(), ..Mi::default() } }
        fn has(&mut self, id: &str, v: Value) { self.has.retain(|h| h.0 != id); self.has.push((id.into(), v)); }
        fn one(&self, id: &str) -> Value {
            let p = &self.has.iter().find(|h| h.0 == id).unwrap().1;
            let models = if self.lists && self.why.is_none() || p["listed"] == true { json!([{"id": "a", "name": "a", "selectable": false}, {"id": "b", "name": "b", "window": {"value": 128000}}, {"id": "c", "name": "c"}]) } else { json!([]) };
            json!({"id": id, "name": p["name"], "catalog": if p["custom"] == true { Value::Null } else { id.into() }, "baseUrl": p["baseUrl"], "driver": "openai-chat", "key": p["how"], "shared": p["shared"] == true, "models": models, "modelsError": self.why})
        }
        fn says(&mut self, m: &str, v: &Value) -> Result<Value, Fault> {
            let (what, v) = (m.trim_start_matches("_litemiyu/"), if v["custom"].is_object() { let mut c = v["custom"].clone(); c["custom"] = true.into(); c } else { v.clone() });
            if !matches!(what, "providers/list" | "providers/catalog" | "presets/list" | "presets/tree" | "settings/list" | "prompt/get" | "providers/test") { self.did.push((what.into(), v.clone())); }
            if what == self.no { return Err(Fault { code: -32602, text: "无法保存：只读".into(), data: Value::Null }); }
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
                "presets/list" => json!({"default": self.usual, "presets": self.presets.iter().map(|p| json!({"id": p, "name": match &**p { "full" => "全部功能", "bare" => "无功能", "mine" => "我的", p => p }})).collect::<Vec<_>>()}),
                "presets/create" => { self.presets.push(said(&v["name"])); json!({}) }
                "presets/rename" => { for p in &mut self.presets { if v["preset"] == **p { *p = said(&v["name"]); } } if v["preset"] == *self.usual { self.usual = said(&v["name"]); } json!({}) }
                "presets/delete" => { self.presets.retain(|p| v["preset"] != **p); json!({}) }
                "presets/tree" => json!({"groups": [{"group": "tools", "title": "工具"}], "features": [{"id": "shell", "group": "tools", "label": "命令"}, {"id": "web", "group": "tools", "label": "联网"}]}),
                "settings/list" => json!({"items": Guide::PROFILE.map(|(_, k)| json!({"key": k, "value": self.set.get(k)}))}),
                "settings/set" if v["key"] == "sessions.default" => { self.usual = said(&v["value"]); json!({}) }
                "settings/set" => { self.set.insert(said(&v["key"]), said(&v["value"])); json!({}) }
                "prompt/set" => { self.prompt = said(&v["text"]); json!({"text": self.prompt}) }
                "prompt/get" => json!({"text": self.prompt, "builtin": self.prompt.is_empty()}),
                "models/default" => { self.chat = said(&v["chat"]); json!({}) }
                _ => json!({}),
            })
        }
        /// Answers till nothing more is asked.
        fn goes(&mut self, g: &mut Guide) { while !g.wants.is_empty() { for (a, m, v) in std::mem::take(&mut g.wants) { self.asks += 1; let r = self.says(m, &v); g.asked.insert(self.asks, (a, Instant::now())); assert!(g.take(self.asks, r)); } } }
        fn names(&self) -> Vec<&str> { self.did.iter().map(|d| &*d.0).collect() }
    }
    fn guide(mi: &mut Mi) -> Guide { let mut g = Guide { env: |_| false, ..Guide::new(false) }; g.read(); mi.goes(&mut g); g }
    /// As it's typed.
    fn types(g: &mut Guide, at: At, t: &str) { g.put(at, t); g.begin(at); g.wrote(); }
    /// Opened from the settings, or gone on with.
    fn opened(mi: &mut Mi, draft: Option<&Value>) -> Guide { let mut g = Guide { env: |_| false, ..draft.map_or_else(|| Guide::new(true), |d| Guide::resume(d, d["again"] == true).unwrap()) }; g.read(); mi.goes(&mut g); g }
    /// Goes to the last page and has it written.
    fn ends(mi: &mut Mi, g: &mut Guide) { for _ in 0..6 { if g.step != Step::Done { g.next(); } } assert_eq!(g.step, Step::Done); g.next(); mi.goes(g); }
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
        // Without a name it's the list that's asked for once more, which costs nothing.
        g.test(true); mi.goes(&mut g);
        assert!(g.wrong.is_none() && g.names && matches!(g.out, Out::Failed(_)));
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
        // What's there can't have another one, and it isn't taken away for that.
        g.put(At::Key, "$OPENAI_API_KEY"); g.begin(At::Key); g.wrote(); g.test(true); mi.goes(&mut g);
        assert!(mi.did.len() == 2 && matches!(g.out, Out::Failed(_)));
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
    fn a_shared_key_does_not_go_to_another_address() {
        for how in ["secret", "env", "none"] {
            let mut mi = Mi::new();
            mi.has("deepseek", json!({"name": "DeepSeek", "baseUrl": "http://here/v1", "shared": true, "how": how}));
            let mut g = guide(&mut mi);
            g.choose(of("deepseek"));
            types(&mut g, At::Url, "http://there/v1");
            assert_eq!(g.needs_key(), how != "none");
            for tests in [true, false] { if how != "none" { g.test(tests); mi.goes(&mut g); assert!(g.wrong.as_ref().is_some_and(|w| w.0 == At::Key) && mi.did.is_empty()); } }
            types(&mut g, At::Key, KEY);
            // What the others share stays what it is.
            assert!(!g.needs_key() && g.notice().is_none());
            g.test(true); mi.goes(&mut g);
            assert!(mi.did.len() == 1 && mi.did[0].1["baseUrl"] == "http://there/v1" && mi.did[0].1["key"] == KEY);
        }
    }
    #[test]
    fn what_was_put_off_waits_until_it_is_asked_for() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        assert!(Guide::goes_on(&g.draft()));
        g.shut = true;
        let d = g.draft();
        assert!(!Guide::goes_on(&d));
        // It's all there, whether there's a default by now or not.
        for bare in [true, false] { assert!(Guide::left(&d, bare).is_some_and(|g| !g.again && !g.shut && g.made == ["openai"])); }
        assert!(Guide::left(&Guide::new(true).draft(), true).is_none() && !Guide::goes_on(&Guide::new(true).draft()));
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
        assert!(g.done && mi.did.is_empty() && mi.has.len() == 1);
    }
    fn groq() -> Mi { let mut mi = Mi { chat: "groq/c".into(), ..Mi::new() }; mi.has("groq", json!({"name": "Groq", "how": "secret"})); mi.set.insert("profile.name".into(), "旧名字".into()); mi.prompt = "旧提示词".into(); mi }
    fn tested(mi: &mut Mi, g: &mut Guide, id: &str) { let v = g.listed().into_iter().find(|v| v.id == id).unwrap(); g.choose(v); g.test(true); mi.goes(g); assert!(g.may_go(), "{:?} {:?}", g.out, g.wrong); }

    // ---------- Nothing the user didn't change is written over ----------

    #[test]
    fn what_was_changed_elsewhere_stays_if_nothing_was_changed_here() {
        let mut mi = groq();
        let d = opened(&mut mi, None).draft();
        // Everything is another thing by now.
        mi.prompt = "新提示词".into(); mi.set.insert("profile.name".into(), "新名字".into()); mi.usual = "mine".into(); mi.chat = "groq/b".into();
        let mut g = opened(&mut mi, Some(&d));
        assert_eq!((g.text(At::Prompt), g.text(At::User), g.pick), ("新提示词", "新名字", Pick::Usual));
        tested(&mut mi, &mut g, "groq");
        // And once more, while it's open.
        mi.prompt = "又新".into(); mi.usual = "bare".into();
        ends(&mut mi, &mut g);
        assert!(g.done && g.kept.is_empty(), "{:?}", g.kept);
        assert_eq!(mi.names(), Vec::<&str>::new());
    }
    #[test]
    fn what_was_changed_here_and_elsewhere_is_left_and_said() {
        let mut mi = groq();
        let mut g = opened(&mut mi, None);
        tested(&mut mi, &mut g, "groq");
        g.chosen = Some("b".into());
        types(&mut g, At::Prompt, "我的提示词"); types(&mut g, At::User, "我的名字"); types(&mut g, At::About, "我的描述");
        g.pick = Pick::Full;
        let d = g.draft();
        mi.prompt = "别处的".into(); mi.set.insert("profile.name".into(), "别处的".into()); mi.chat = "groq/a".into();
        let mut g = opened(&mut mi, Some(&d));
        assert_eq!((g.text(At::Prompt), g.text(At::User)), ("我的提示词", "我的名字"));
        ends(&mut mi, &mut g);
        // What nobody else changed is written. What's left is said, and then it goes on.
        assert_eq!(mi.names(), ["settings/set"]);
        assert_eq!((mi.prompt.as_str(), mi.set["profile.name"].as_str(), mi.set["profile.about"].as_str(), mi.chat.as_str()), ("别处的", "别处的", "我的描述", "groq/a"));
        assert_eq!(g.kept, [zh!("AI 提示词"), zh!("用户名称"), zh!("默认模型")]);
        assert!(!g.done && g.step == Step::Done && !g.has_back() && !g.is_touched());
        g.next(); mi.goes(&mut g);
        assert!(g.done && mi.did.len() == 1);
    }
    #[test]
    fn the_usual_preset_is_kept_if_it_was_changed_elsewhere() {
        let mut mi = Mi { usual: "mine".into(), ..groq() };
        let mut g = opened(&mut mi, None);
        // Where there's another than the one with everything, that one is what's offered first.
        assert_eq!(g.pick, Pick::Usual);
        tested(&mut mi, &mut g, "groq");
        g.pick = Pick::Full;
        mi.usual = "bare".into();
        ends(&mut mi, &mut g);
        assert_eq!((mi.usual.as_str(), &g.kept[..]), ("bare", &[zh!("默认预设")][..]));
    }
    #[test]
    fn a_preset_that_is_there_is_offered_first_in_the_first_guide_too() {
        let mut mi = Mi { usual: "mine".into(), ..Mi::new() };
        assert_eq!(guide(&mut mi).pick, Pick::Usual);
    }
    #[test]
    fn opened_and_closed_it_leaves_nothing() {
        let mut mi = groq();
        let mut g = opened(&mut mi, None);
        assert!(!g.is_touched());
        // Tested as it is, that's no change either.
        tested(&mut mi, &mut g, "groq");
        g.next(); g.next();
        assert!(!g.is_touched());
        types(&mut g, At::User, "x");
        assert!(g.is_touched());
        types(&mut g, At::User, "旧名字");
        assert!(!g.is_touched());
        types(&mut g, At::User, "");
        let d = g.draft();
        assert!(g.is_touched() && !d.to_string().contains("旧提示词"));
        // That it's to be empty is remembered as well.
        let mut g = opened(&mut mi, Some(&d));
        assert_eq!(g.text(At::User), "");
        tested(&mut mi, &mut g, "groq");
        ends(&mut mi, &mut g);
        assert_eq!((mi.did.len(), mi.set["profile.name"].as_str()), (1, ""));
    }
    #[test]
    fn a_model_that_was_chosen_elsewhere_stays() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        g.next(); types(&mut g, At::User, "小林");
        let d = g.draft();
        mi.chat = "own/x".into(); mi.prompt = "终端里的".into();
        let mut g = opened(&mut mi, Some(&d));
        ends(&mut mi, &mut g);
        assert_eq!((mi.chat.as_str(), mi.prompt.as_str(), mi.set["profile.name"].as_str(), &g.kept[..]), ("own/x", "终端里的", "小林", &[zh!("默认模型")][..]));
        // Even if the provider was taken away there.
        let mut g = with_key(&mut Mi::new(), "openai");
        let mut mi = Mi { chat: "own/x".into(), ..Mi::new() };
        ends(&mut mi, &mut g);
        assert!(g.stuck.is_none() && g.kept == [zh!("默认模型")] && mi.chat == "own/x");
    }
    #[test]
    fn what_was_written_before_it_went_wrong_counts_as_known() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        types(&mut g, At::User, "一");
        mi.no = "models/default";
        ends(&mut mi, &mut g);
        assert!(g.stuck.is_some() && mi.set["profile.name"] == "一");
        types(&mut g, At::User, "二");
        mi.no = "";
        g.next(); mi.goes(&mut g);
        assert!(g.done && g.kept.is_empty() && mi.set["profile.name"] == "二");
    }

    // ---------- Keys ----------

    #[test]
    fn it_is_said_that_a_key_is_replaced() {
        let mut mi = groq();
        let mut g = opened(&mut mi, None);
        let v = g.listed()[0].clone();
        g.choose(v);
        assert!(!g.notice().is_some());
        types(&mut g, At::Key, KEY);
        assert!(g.notice().is_some());
        // Left empty, nothing is done to it.
        types(&mut g, At::Key, ""); g.test(true); mi.goes(&mut g);
        assert!(!g.notice().is_some() && mi.did.is_empty());
        types(&mut g, At::Key, KEY); g.test(true); mi.goes(&mut g);
        assert!(!g.notice().is_some() && mi.names() == ["providers/update"]);
        // One of this guide itself was written a moment ago.
        let mut g = with_key(&mut Mi::new(), "openai");
        assert!(!g.notice().is_some());
        types(&mut g, At::Key, "sk-2");
        // It may be another one by now, and nobody can see that.
        assert!(g.notice().is_some());
    }
    #[test]
    fn a_key_is_hidden_again_once_its_page_is_left() {
        let mut mi = Mi::new();
        for leave in [|g: &mut Guide| g.back(), |g: &mut Guide| g.next()] as [fn(&mut Guide); 2] {
            let mut g = with_key(&mut mi, "openai");
            g.eye = true; g.begin(At::Key);
            assert!(!g.edits[&At::Key].secret);
            leave(&mut g);
            assert!(g.edits[&At::Key].secret && !g.eye);
        }
    }

    // ---------- Tests ----------

    #[test]
    fn with_another_address_the_list_is_asked_for_again() {
        let mut mi = Mi { why: Some("HTTP 404"), ..Mi::new() };
        let mut g = own(&mut mi, "mine");
        assert!(g.names);
        mi.why = None;
        types(&mut g, At::Url, "http://127.0.0.1:2/v1");
        g.test(true); mi.goes(&mut g);
        assert_eq!((g.wrong.clone(), g.out.clone(), g.names), (None, Out::Good(3), false));
        // It was mi that went away, and nothing is known of the provider.
        mi.no = "providers/add";
        let g = own(&mut mi, "two");
        assert!(matches!(g.out, Out::Failed(_)) && !g.names);
    }
    #[test]
    fn nothing_is_changed_while_it_is_tested() {
        let mut g = guide(&mut Mi::new());
        g.own(); g.put(At::Id, "mine"); g.put(At::Url, "http://127.0.0.1:1/v1"); g.test(true);
        g.set_api(1);
        assert_eq!(g.api, 0);
    }
    #[test]
    fn what_was_not_tested_is_there_after_another_was_looked_at() {
        let mut g = guide(&mut Mi::new());
        g.own(); types(&mut g, At::Id, "mine"); types(&mut g, At::Url, "http://127.0.0.1:1/v1"); types(&mut g, At::Key, KEY); g.set_api(2);
        g.back(); g.choose(of("openai"));
        assert!(g.text(At::Url).is_empty() && g.text(At::Key).is_empty() && g.api == 0);
        g.back(); g.own();
        assert_eq!((g.text(At::Id), g.text(At::Url), g.text(At::Key), g.api, g.lost), ("mine", "http://127.0.0.1:1/v1", "", 2, true));
    }

    // ---------- Presets ----------

    #[test]
    fn a_name_is_checked_as_it_is_typed() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        for _ in 0..3 { g.next(); }
        g.pick = Pick::New; g.next();
        for bad in ["有 空格", "a.b", "-a", "a'b\"c", &"长".repeat(33), "mine", "full", "bare"] {
            types(&mut g, At::Called, bad);
            assert!(g.wrong.as_ref().is_some_and(|w| w.0 == At::Called) && !g.may_go(), "{bad}");
            g.next();
            assert_eq!(g.view, View::New);
        }
        for good in ["只看", "a/b", "it's", &"长".repeat(32)] { types(&mut g, At::Called, good); assert!(g.wrong.is_none() && g.may_go(), "{good}"); }
    }
    #[test]
    fn with_another_name_the_one_before_is_gone() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        for _ in 0..3 { g.next(); }
        g.pick = Pick::New; g.next(); types(&mut g, At::Called, "一"); g.next();
        mi.no = "models/default";
        g.next(); mi.goes(&mut g);
        assert!(g.stuck.is_some() && mi.presets.contains(&"一".into()));
        let d = g.draft();
        let mut g = opened(&mut mi, Some(&d));
        g.back(); g.next(); types(&mut g, At::Called, "二"); g.next();
        mi.no = "";
        g.next(); mi.goes(&mut g);
        assert!(g.done && g.kept.is_empty(), "{:?} {:?}", g.stuck, g.kept);
        assert_eq!((&mi.presets[3..], mi.usual.as_str()), (&["二".to_owned()][..], "二"));
    }

    // ---------- Providers that were tried ----------

    fn ids(mi: &Mi) -> Vec<&str> { mi.has.iter().map(|h| &*h.0).collect() }
    #[test]
    fn what_was_only_tried_stays_until_it_is_said_otherwise() {
        let mut mi = Mi::new();
        mi.has("old", json!({"name": "Old", "how": "secret"}));
        let mut g = guide(&mut mi);
        for id in ["openai", "deepseek", "zai"] { g.choose(of(id)); g.put(At::Key, KEY); g.test(true); mi.goes(&mut g); }
        assert_eq!(g.unused(), ["openai", "deepseek"]);
        // It's known after it was closed as well.
        let d = g.draft();
        let mut g = opened(&mut mi, Some(&d));
        for _ in 0..4 { g.next(); }
        assert_eq!((g.step, g.unused()), (Step::Done, vec!["openai".to_owned(), "deepseek".to_owned()]));
        g.take_away("openai"); mi.goes(&mut g);
        assert_eq!((g.step, g.unused(), ids(&mi)), (Step::Done, vec!["deepseek".to_owned()], vec!["old", "deepseek", "zai"]));
        assert_eq!(mi.did.last().unwrap(), &("providers/remove".into(), json!({"id": "openai", "forgetKey": true})));
        g.next(); mi.goes(&mut g);
        assert!(g.done && ids(&mi) == ["old", "deepseek", "zai"]);
    }
    #[test]
    fn what_is_used_elsewhere_by_now_is_not_taken_away() {
        let mut mi = Mi::new();
        let mut g = with_key(&mut mi, "openai");
        g.choose(of("deepseek")); g.put(At::Key, KEY); g.test(true); mi.goes(&mut g);
        mi.chat = "openai/b".into();
        g.take_away("openai"); mi.goes(&mut g);
        assert_eq!((ids(&mi), g.unused()), (vec!["openai", "deepseek"], vec!["deepseek".to_owned()]));
        assert_eq!(g.bad.get("drop").map(|e| &**e), Some("openai 正在使用，未删除"));
        g.go(Step::Done);
        assert!(!g.bad.contains_key("drop"));
    }
    #[test]
    fn what_was_not_added_here_is_not_listed() {
        let mut mi = Mi { no: "providers/add", ..Mi::new() };
        let mut g = with_key(&mut mi, "openai");
        assert!(matches!(g.out, Out::Failed(_)));
        mi.no = "";
        // Somebody adds the same one in the meantime.
        mi.has("openai", json!({"name": "OpenAI", "how": "secret"}));
        g.choose(of("deepseek")); g.put(At::Key, KEY); g.test(true); mi.goes(&mut g);
        assert!(g.may_go() && g.unused().is_empty());
        ends(&mut mi, &mut g);
        assert!(g.done && ids(&mi) == ["openai", "deepseek"] && !mi.names().contains(&"providers/remove"));
    }
    #[test]
    fn a_key_that_was_added_elsewhere_meanwhile_is_not_replaced_unsaid() {
        let mut mi = Mi::new();
        let mut g = guide(&mut mi);
        g.choose(of("openai")); types(&mut g, At::Key, KEY);
        mi.has("openai", json!({"name": "OpenAI", "how": "secret"}));
        assert!(g.notice().is_none());
        g.test(true); mi.goes(&mut g);
        assert!(mi.did.is_empty() && g.notice().is_some() && !g.works());
        g.test(true); mi.goes(&mut g);
        assert_eq!(mi.names(), ["providers/update"]);
        // Tested once more, nothing is written.
        g.test(true); mi.goes(&mut g);
        assert_eq!(mi.did.len(), 1);
    }

    // ---------- The model ----------

    #[test]
    fn a_default_that_is_there_is_only_changed_by_hand() {
        for chat in ["@lite", "other/x"] {
            let mut mi = Mi { chat: chat.into(), ..groq() };
            let mut g = opened(&mut mi, None);
            tested(&mut mi, &mut g, "groq");
            assert!(g.chosen.is_none() && !g.is_touched());
            ends(&mut mi, &mut g);
            assert!(g.done && mi.did.is_empty() && mi.chat == chat);
            // By hand, it is.
            let mut g = opened(&mut mi, None);
            tested(&mut mi, &mut g, "groq");
            g.next_model(1);
            ends(&mut mi, &mut g);
            assert!(g.done && mi.chat == "groq/b");
        }
    }

    // ---------- Own ones ----------

    fn relay() -> Mi { let mut mi = Mi { chat: "relay/b".into(), ..Mi::new() }; mi.has("relay", json!({"name": "中转站", "custom": true, "baseUrl": "http://old/v1", "how": "secret"})); mi }
    #[test]
    fn an_own_one_is_always_a_new_one() {
        let mut mi = relay();
        let mut g = opened(&mut mi, None);
        g.own();
        assert_eq!((g.text(At::Id), g.text(At::Url)), ("", ""));
        types(&mut g, At::Id, "relay"); types(&mut g, At::Url, "http://new/v1");
        assert!(g.notice().is_none() && g.saved_one().is_none());
        g.test(true); mi.goes(&mut g);
        assert!(g.wrong.as_ref().is_some_and(|w| w.0 == At::Id) && mi.did.is_empty());
        // One that's been added since is no other case.
        types(&mut g, At::Id, "two");
        mi.has("two", json!({"name": "two", "custom": true, "baseUrl": "http://theirs/v1", "how": "secret"}));
        g.test(true); mi.goes(&mut g);
        assert!(g.wrong.as_ref().is_some_and(|w| w.0 == At::Id) && mi.did.is_empty() && !g.works());
        // What was added here can be put right here.
        types(&mut g, At::Id, "three"); types(&mut g, At::Key, KEY); g.test(true); mi.goes(&mut g);
        assert!(g.may_go(), "{:?}", g.wrong);
        types(&mut g, At::Url, "http://newer/v1"); g.test(true); mi.goes(&mut g);
        assert_eq!((mi.names(), g.may_go()), (vec!["providers/add", "providers/update"], true));
        // Then it's among the others, and the next one is new again.
        g.back(); g.own();
        assert!(g.text(At::Id).is_empty() && g.text(At::Url).is_empty() && g.listed().iter().any(|v| v.id == "three"));
    }
    #[test]
    fn the_old_key_does_not_go_to_a_new_address() {
        let mut mi = relay();
        let mut g = opened(&mut mi, None);
        let v = g.listed().into_iter().find(|v| v.id == "relay").unwrap();
        // It isn't among those of the catalog, even if that was read.
        g.catalog = Some(json!({"all": [{"id": "groq"}]}));
        g.choose(v.clone()); g.back();
        assert!(g.view == View::List);
        g.choose(v);
        assert!(g.is_placed() && g.text(At::Url) == "http://old/v1" && g.notice().is_none() && !g.is_touched());
        types(&mut g, At::Url, "http://new/v1");
        assert!(g.notice().is_some_and(|n| n.1.contains("地址")));
        for tests in [true, false] { g.test(tests); mi.goes(&mut g); assert!(g.wrong.as_ref().is_some_and(|w| w.0 == At::Key) && mi.did.is_empty()); }
        types(&mut g, At::Key, KEY); g.test(true); mi.goes(&mut g);
        assert_eq!(mi.did, [("providers/update".into(), json!({"id": "relay", "key": KEY, "baseUrl": "http://new/v1", "driver": "openai-chat"}))]);
    }
    #[test]
    fn an_address_that_was_changed_elsewhere_is_not_written_over() {
        let mut mi = relay();
        let mut g = opened(&mut mi, None);
        let v = g.listed().into_iter().find(|v| v.id == "relay").unwrap();
        g.choose(v); types(&mut g, At::Url, "http://new/v1"); types(&mut g, At::Key, KEY);
        let d = g.draft();
        mi.has[0].1["baseUrl"] = "http://theirs/v1".into();
        g.test(true); mi.goes(&mut g);
        assert!(mi.did.is_empty() && g.text(At::Url) == "http://theirs/v1" && !g.works());
        let g = opened(&mut mi, Some(&d));
        assert_eq!(g.text(At::Url), "http://theirs/v1");
    }
}
