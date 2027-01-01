//! What presses and keys do in the window for settings, and how what's chosen there takes effect. It lies over the rest like a dialog, and everything it knows is gone once it closes.

use serde_json::{Value, json};

use qingqi::paint::{Kind, Quad};

use super::*;
use crate::bend::Swell;
use crate::settings::{APIS, Ask, At, Can, GIT, GROUND, List, OWN, Of, Own, Press, SEEK, Settings, Sub, TABS, TONGUE, Then, Topic, UNITS, said};
use crate::words::{tr, tr_as};
use super::settings_view::{NAV, PAGES};

/// One of several: what's set by it, and what it's called.
pub type Choice = (Value, String);
/// So many can be beside each other. More of them are in a list.
const BESIDE_EACH: usize = 4;
/// The browsers that are looked for by their names, and what they're called.
const BROWSERS: [(&str, &str); 4] = [("google-chrome-stable", "Google Chrome"), ("google-chrome", "Google Chrome"), ("chromium", "Chromium"), ("chromium-browser", "Chromium")];
/// One of this program's own, by its name in the file.
fn own(name: &str) -> Option<&'static Own> { OWN.iter().chain(&GIT).find(|o| o.name == name) }

fn design() -> PathBuf { crate::own::config().join("design.conf") }
/// What the file for how qingqi looks says of the ground of menus.
fn ground() -> String {
    let s = std::fs::read_to_string(design()).unwrap_or_default();
    s.lines().filter_map(|l| l.split('#').next()?.split_once('=')).filter(|(k, _)| k.trim() == GROUND).last().map_or(String::new(), |(_, v)| v.trim().into())
}

/// How it comes and goes.
#[derive(Default)]
pub struct Seen { swell: Swell, /** What's still seen of it after it was closed. */ left: Option<Left>, /** Something else was over the rest in the last frame. */ other: bool }
/// How it was last seen, what was pointed at there, how large the window was, and what it knew.
struct Left { el: El, hot: String, of: ((f32, f32), f32), sets: Option<Box<Settings>> }
fn dim(q: &mut Quad, clear: f32) { q.color[3] = (q.color[3] as f32 * clear).round() as u8; }
/// Has all of it smaller, around the middle of a frame this large, and less clear.
fn swell(v: &mut [Quad], (scale, clear): (f32, f32), all: [f32; 2]) {
    let on = |v: f32, i: usize| { let m = all[i % 2] / 2.0; m + (v - m) * scale };
    for q in v {
        dim(q, clear);
        q.rect = [on(q.rect[0], 0), on(q.rect[1], 1), q.rect[2] * scale, q.rect[3] * scale];
        q.clip = std::array::from_fn(|i| on(q.clip[i], i));
        (q.radius, q.line) = (q.radius * scale, q.line * scale);
        // A shadow would show through what it's under, and make that darker.
        if q.kind == Kind::Shadow { q.uv[0] = 1.0; }
    }
}

/// Has what's in here go on beyond its ends, and leaves what's beside it alone.
pub(super) fn fade_in(v: &mut [qingqi::paint::Quad], r: [f32; 4], s: &qingqi::scroll::Scroll, k: f32) {
    let beside: Vec<(usize, u8)> = v.iter().enumerate().filter(|(_, q)| q.rect[0] + q.rect[2] <= r[0] || q.rect[0] >= r[0] + r[2]).map(|(i, q)| (i, q.color[3])).collect();
    menu::fade(v, r, (s.at > 0.5, s.at < s.most() - 0.5), k);
    for (i, a) in beside { v[i].color[3] = a; }
}

impl App {
    pub(super) fn in_sets(&self) -> bool { matches!(self.dialog, Some(Dialog::Settings)) && self.sets.is_some() }
    /// The text of several lines there that's written in.
    pub(super) fn sets_area(&mut self) -> Option<&mut Area> { if !self.in_sets() { return None; } let s = self.sets.as_mut()?; if s.sure.is_some() { return None; } s.areas.get_mut(s.typed.as_ref()?) }
    /// The same for a single line.
    pub(super) fn sets_line(&mut self) -> Option<&mut TextEdit> { if !self.in_sets() { return None; } let s = self.sets.as_mut()?; if s.sure.is_some() { return None; } let at = s.typed.as_ref()?; if s.areas.contains_key(at) { None } else { s.edits.get_mut(at) } }

    /// Asks mi what's wanted.
    pub(super) fn sets_ask(&mut self) {
        let Some(s) = &mut self.sets else { return };
        while !s.wants.is_empty() { for (a, m, v) in std::mem::take(&mut s.wants) { match self.desk.config(m, v) { Some(n) => { s.asked.insert(n, (a, Instant::now())); } None => s.unasked(a) } } }
        if std::mem::take(&mut s.again) { self.desk.relearn(); }
        for (at, v) in std::mem::take(&mut s.todo) { self.own_set(at, v); }
    }
    pub(super) fn sets_came(&mut self, n: u64, r: Result<Value, crate::acp::Fault>) {
        let Some(s) = &mut self.sets else { return };
        if !s.take(n, r) { return; }
        if s.shut {
            // Nobody sees it beside what it's about any more.
            let bad = s.came.iter().find(|c| matches!(c.0, Ask::Put(_)) && !c.1).map(|c| c.2.clone());
            if !s.is_saving() { self.sets_end(); }
            if let Some(b) = bad { self.tell(tr!("无法保存：{}", b)); }
            return;
        }
        s.read_rest();
        self.sets_ask();
    }
    /// mi has begun, or ended, and may be another one than before.
    pub(super) fn sets_can(&mut self) {
        let can = if self.desk.ready && !self.desk.unmoved { self.desk.can.clone() } else { Value::Null };
        let Some(s) = &mut self.sets else { return };
        if s.can == can { return; }
        if s.shut { return self.sets_end(); }
        s.can = can;
        s.came.retain(|c| !matches!(c.0, Ask::List(_)));
        if let Some(p) = s.page { s.read_page(p, false); }
        self.sets_ask();
    }

    // ---------- What's chosen ----------

    /// What one of this program's own is now.
    pub(super) fn own_now(&self, name: &str) -> Value {
        match name {
            "stop-at-start" => self.set.stops().into(), "fold-steps" => self.set.tucks().into(), "notify" => self.set.notify.into(),
            "language" => self.set.language().into(),
            "colors" => self.keep.shade.unwrap_or(self.set.shade).name().into(),
            "unstaged" => if self.keep.takes { "all" } else { "ask" }.into(),
            GROUND => self.sets.as_ref().map_or("", |s| &s.ground).into(),
            "expand-thoughts" => self.set.own.whole.into(), "thinking-lines" => (self.set.all().think as i64).into(), "command-lines" => (self.set.all().lines as i64).into(), "output-lines" => (self.set.all().outs as i64).into(),
            "browser" => self.set.web.program.as_str().into(), "browser-ai" => self.set.lends.into(), "link-titles" => self.set.pages.into(), "search" => if self.sets.as_ref().is_some_and(|s| s.seeks) || !self.seek_own().is_empty() { "own" } else { self.set.web.search.as_str() }.into(),
            _ => self.set.nums.get(name).map_or(Value::Null, |n| n.to_string().into()),
        }
    }
    /// Nobody has set it to anything else.
    pub(super) fn own_usual(&self, name: &str) -> bool {
        match name {
            "stop-at-start" => self.set.stop.is_none(), "fold-steps" => self.set.tuck.is_none(), "expand-thoughts" => self.set.whole.is_none(), "browser-ai" => self.set.lends, "link-titles" => self.set.pages, "browser" | "search" => look::usual(name) == self.own_now(name).as_str(), SEEK => true, "notify" => !self.set.notify, "language" => self.set.tongue.is_none(),
            "colors" => self.own_now(name) == "system", GROUND => self.own_now(name) == "",
            "unstaged" => !self.keep.takes,
            _ => look::KEYS.iter().find(|k| k.name == name).is_none_or(|k| self.set.nums.get(name) == Some(k.usual)),
        }
    }
    /// The address that's searched with, if it's none of those that have a name here.
    fn seek_own(&self) -> &str { let s = self.set.web.search.as_str(); if ["auto", crate::web::GOOGLE, crate::web::BING].contains(&s) { "" } else { s } }
    fn own_set(&mut self, at: At, v: Value) {
        let name = match at { At::Own(n) => n, At::Git(_) => { self.keep.takes = v == "all"; return self.save(); } _ => return };
        // To write one of one's own begins with nothing, and changes nothing yet.
        if name == "search" && let Some(s) = &mut self.sets { s.seeks = v == "own"; if s.seeks { s.begin(&At::Own(SEEK), true); return; } }
        let (name, at) = if name == SEEK { ("search", SEEK) } else { (name, name) };
        let v = match v { Value::Null => None, Value::Bool(b) => Some(if b { "yes" } else { "no" }.to_owned()), v => Some(said(&v)) };
        let most = look::KEYS.iter().find(|k| k.name == name).map_or(0.0, |k| k.most);
        let bad = v.as_ref().filter(|v| own(name).is_some_and(|o| matches!(o.can, Can::Count(_))) && !v.parse::<u32>().is_ok_and(|n| n as f32 <= most)).map(|_| tr!("应为 {} 到 {} 的整数", 0, most)).or_else(|| v.as_ref().filter(|v| at == SEEK && !(v.contains("%s") && (v.starts_with("https://") || v.starts_with("http://")))).map(|_| tr("应为网址，用 %s 代表要搜索的内容").into()));
        // What's usual needn't be written.
        let v = v.filter(|v| match name { GROUND => !v.is_empty(), _ => match look::KEYS.iter().find(|k| k.name == name) { Some(k) => v.parse() != Ok(k.usual), None => look::usual(name) != Some(v) } });
        let r = match bad { Some(b) => Err(b), None => look::write(&if name == GROUND { design() } else { keep::settings() }, name, v.as_deref()).map_err(|e| tr!("无法保存：{}", e)) };
        if let Some(s) = &mut self.sets {
            let good = r.is_ok();
            s.own_came(&At::Own(at), r.err());
            if !good { return; }
            if name == "search" { s.seeks = false; s.edits.remove(&At::Own(SEEK)); }
            if name == GROUND { s.ground = ground(); }
            // The AI is told of the browser as a session begins.
            if name.starts_with("browser") { s.fresh = true; }
            // mi says some of what's shown here, and says it in the same language.
            if name == "language" && s.item(TONGUE).is_some() { s.put(At::Lite(TONGUE.into()), v.map_or("auto".into(), Value::from)); }
        }
        // The button in the sidebar had the last word until now.
        if name == "colors" && self.keep.shade.take().is_some() { self.save(); self.tone = look::tone(&self.theme, self.set.shade); }
        self.reread();
        self.sets_owns();
    }
    /// Has the window know those that are numbers, as they're written in.
    fn sets_owns(&mut self) {
        let v = OWN.iter().filter(|o| matches!(o.can, Can::Count(_))).map(|o| (o.name, said(&self.own_now(o.name)))).chain([(SEEK, self.seek_own().to_owned())]).collect();
        if let Some(s) = &mut self.sets { s.own = v; }
    }
    /// The effort by the name that mi has for it, if any session has told that.
    fn effort(&self, e: &str) -> String { self.desk.sessions.iter().flat_map(|s| &s.effort.all).find(|o| o.0 == e).map_or(e.into(), |o| o.1.clone()) }
    /// What this can be. Nothing if it isn't one of several.
    pub(super) fn options(&self, at: &At) -> Vec<Choice> {
        let Some(s) = &self.sets else { return vec![] };
        let of = |v: &[(&'static str, &'static str)]| v.iter().map(|(a, b)| ((*a).into(), tr(b).into())).collect::<Vec<Choice>>();
        let count = |v: &[&str]| v.iter().enumerate().map(|(i, b)| (i.into(), (*b).into())).collect::<Vec<Choice>>();
        match at {
            At::Own(n) | At::Git(n) => {
                let mut v = match own(n).map(|o| &o.can) { Some(Can::One(v)) => of(v), Some(Can::Browser) => { let mut v: Vec<Choice> = vec![("auto".into(), tr("自动").into())]; for (n, called) in BROWSERS { if crate::web::find(n).is_some() && !v.iter().any(|o| o.1 == called) { v.push((n.into(), called.into())); } } v.push(("off".into(), tr("不使用").into())); v }
                    // What it comes to by itself is said with it.
                    Some(Can::Search) => vec![("auto".into(), tr!("自动（{}）", if crate::web::engine("auto") == crate::web::BING { tr("必应") } else { tr("谷歌") })), (crate::web::GOOGLE.into(), tr("谷歌").into()), (crate::web::BING.into(), tr("必应").into()), ("own".into(), tr("自定义").into())],
                    _ => vec![] };
                let now = self.own_now(n);
                // One that was written by hand is there too.
                if !v.is_empty() && !v.iter().any(|o| o.0 == now) { let t = said(&now); let t = t.split_once("://").map_or(t.as_str(), |t| t.1.split('/').next().unwrap_or(t.1)).to_owned(); v.push((now, t)); }
                v
            }
            At::Lite(k) => s.item(k).and_then(|i| i["choices"].as_array()).into_iter().flatten().map(|c| (c["value"].clone(), said(&c["label"]))).collect(),
            // Nobody counts in seconds here, unless that was written by hand.
            At::Unit(k) => UNITS.iter().filter(|u| u.0 != 's' || s.unit(k) == 's').map(|(u, n)| (u.to_string().into(), tr(n).into())).collect(),
            At::Page => s.pages().map(|p| (format!("{:?}", p.0).into(), tr_as(p.2, "page").into())).collect(),
            At::Tab => count(&TABS.map(|t| tr_as(t, "tab"))[..s.tabs()]),
            At::Provider(_, Of::Api) => of(&APIS),
            At::Model(_, _, Of::Inputs) => vec![(json!(["text"]), tr("文字").into()), (json!(["text", "image"]), tr("文字、图像").into())],
            At::Model(p, m, Of::Effort) => s.provider(p).and_then(|p| p.model(m)).map_or(vec![], |m| std::iter::once((Value::Null, tr("默认").into())).chain(m.efforts.iter().map(|e| ((&**e).into(), self.effort(e)))).collect()),
            At::New(Of::Api) => count(&APIS.map(|a| tr(a.1))),
            At::New(Of::Auth) => count(&[tr("密钥"), tr("环境变量"), tr("无")][..if matches!(s.sub(), Some(Sub::Vendor(None))) { 3 } else { 2 }]),
            At::New(Of::Base) => s.presets.as_ref().and_then(|p| p["presets"].as_array()).into_iter().flatten().enumerate().map(|(i, p)| (i.into(), if p["builtin"] == true { said(&p["name"]) } else { tr!("复制“{}”", said(&p["name"])) })).collect(),
            _ => vec![],
        }
    }
    /// Which of them it is.
    pub(super) fn option(&self, at: &At) -> Option<usize> {
        let s = self.sets.as_ref()?;
        let now = match at {
            At::Own(n) | At::Git(n) => self.own_now(n), At::Lite(k) => s.value(k)?.clone(), At::Unit(k) => s.unit(k).to_string().into(), At::Page => format!("{:?}", s.page?).into(), At::Tab => s.tab.into(),
            At::New(Of::Api) => s.api.into(), At::New(Of::Auth) => s.auth.into(), At::New(Of::Base) => s.base.into(),
            at if let Some(v) = s.hope(at) => v.clone(),
            At::Model(p, m, Of::Inputs) => return Some((s.provider(p)?.model(m)?.inputs.now.contains("image")) as usize),
            At::Model(p, m, Of::Effort) => { let e = &s.provider(p)?.model(m)?.effort; if e.own { (&*e.now).into() } else { Value::Null } }
            at => s.now(at).into(),
        };
        self.options(at).iter().position(|o| o.0 == now)
    }
    /// How many there are depends on the user or on what's installed. However few they are now, they're always in a list.
    pub(super) fn varies(at: &At) -> bool { match at { At::Lite(k) => k == "sessions.default", At::Own(n) => *n == "browser", _ => false } }
    /// They're beside each other, and not in a list.
    pub(super) fn beside_each(v: &[Choice]) -> bool { v.len() <= BESIDE_EACH && v.iter().map(|o| qingqi::area::wide(o.1.chars().next().unwrap_or(' ')) as usize * o.1.chars().count() + o.1.chars().count()).sum::<usize>() <= 36 }
    /// What's in the list of a button.
    fn sets_rows(&self, at: &At, find: &str) -> Vec<Row> {
        let Some(s) = &self.sets else { return vec![] };
        let models = matches!(at, At::Chat | At::Sight | At::Tier(_));
        let c = if models { crate::desk::Choice { now: s.now(at), all: s.choices(at) } } else { let v = self.options(at); crate::desk::Choice { now: self.option(at).map_or(String::new(), |i| i.to_string()), all: v.into_iter().enumerate().map(|(i, o)| (i.to_string(), o.1, String::new())).filter(|o| menu::bare(&o.1).contains(&menu::bare(find))).collect() } };
        menu::models(&c, if models { find } else { "" }).into_iter().map(|r| match r {
            Row::Do(mut e) => { if let Cmd::Model(v) = &e.cmd { let v = if models { v.as_str().into() } else { v.parse::<usize>().ok().and_then(|i| self.options(at).into_iter().nth(i)).map_or(Value::Null, |o| o.0) }; e.cmd = Cmd::Set(Press::Put(at.clone(), v)); } Row::Do(e) }
            Row::Head(_) if !models => Row::Head(tr("无匹配项").into()),
            r => r,
        }).collect()
    }
    /// The list that's open, by what's looked for in it. None if it's another one.
    pub(super) fn sets_menu(&self, m: &Menu) -> Option<Vec<Row>> { let at = self.sets.as_ref()?.picks.as_ref()?; (m.from == menu::From::Button(at.key())).then(|| self.sets_rows(at, m.find.as_ref().map_or("", |f| &f.text))) }
    fn sets_pick(&mut self, at: At) {
        let rows = self.sets_rows(&at, "");
        let long = rows.len() > 12;
        let plain = !matches!(at, At::Chat | At::Sight | At::Tier(_));
        let (key, wide) = (at.key(), self.rect(&at.key()).map_or(0.0, |r| r[2]));
        if let Some(s) = &mut self.sets { s.picks = Some(at); }
        self.drop(&key, Side::Below, rows);
        if let Some(m) = &mut self.menu { (m.least, m.most) = (wide.max(if long { 260.0 } else { 0.0 }), self.look.h32 * 9.5); if long { m.find = Some(TextEdit::default()); } m.plain = plain; }
    }
    /// Sets one. This program's own take effect at once, and the others once mi has said so.
    fn sets_put(&mut self, at: At, v: Value) {
        if matches!(at, At::Own(_) | At::Git(_)) { return self.own_set(at, v); }
        let Some(s) = &mut self.sets else { return };
        let n = v.as_u64().unwrap_or(0) as usize;
        match at { At::New(Of::Auth) => s.auth = n, At::New(Of::Api) => s.api = n, At::New(Of::Base) => s.base = n, At::Tab => s.part(n), At::Page => if let Some(p) = crate::settings::TOPICS.iter().find(|p| v == format!("{:?}", p.0)) { s.turn(p.0); }, at => { let usual = matches!(&at, At::Lite(k) if s.item(k).is_some_and(|i| i["default"] == v)); s.put(at, if usual { Value::Null } else { v }); } }
    }

    // ---------- Presses ----------

    pub(super) fn sets_act(&mut self, a: Press, w: &mut Window) {
        if let Press::Begin(p) = a {
            (self.menu, self.picker, self.over_side, self.panel.over) = (None, None, false, false);
            self.unpeek();
            let can = if self.desk.ready && !self.desk.unmoved { self.desk.can.clone() } else { Value::Null };
            let s = self.sets.get_or_insert_with(|| { let mut s = Settings::new(can); s.ground = ground(); Box::new(s) });
            s.shut = false;
            s.turn(p);
            (s.focus, s.ring) = (format!("page-{p:?}"), false);
            self.dialog = Some(Dialog::Settings);
            self.sets_owns();
            return self.sets_ask();
        }
        let Some(s) = &mut self.sets else { return };
        match a {
            Press::Begin(_) | Press::Several(_) => {}
            Press::Turn(p) => { s.leave(); s.turn(p); }
            Press::Open(sub) => {
                // It may have been found from another page.
                s.edits.remove(&At::All);
                let home = if matches!(sub, Sub::Preset(_) | Sub::AddPreset) { Topic::Presets } else { Topic::Models };
                if s.page != Some(home) { s.turn(home); }
                s.tab = 0;
                s.open(sub);
            }
            Press::Show(sub) => s.show(sub),
            Press::Copy(id) => { s.open(Sub::AddPreset); s.base = s.preset_ids().iter().position(|p| *p == id).unwrap_or(0); }
            Press::Back => { s.back(); }
            Press::Field(at) => { s.focus = at.key(); s.begin(&at, true); }
            Press::Save(at) => {
                // Only one page has a button for all that's written there.
                if matches!(at, At::New(_)) { s.add(); } else if !matches!(at, At::All | At::Here) { s.commit(at); }
            }
            Press::Leave(at) => { s.edits.remove(&at); s.areas.remove(&at); s.came.retain(|c| c.0 != Ask::Put(at.clone())); if s.typed.as_ref() == Some(&at) { s.typed = None; } }
            Press::Put(at, v) => self.sets_put(at, v),
            // Nobody could write that again.
            Press::Usual(at) if s.areas.contains_key(&at) && !s.now(&at).trim().is_empty() => { let title = if at == At::Prompt { tr("清空提示词？").into() } else { tr!("恢复默认：{}？", match &at { At::Lite(k) => s.item(k).map_or(String::new(), |i| said(&i["label"])), _ => String::new() }) }; s.sure = Some(crate::settings::Sure { title, about: tr("当前内容将删除，无法恢复。").into(), yes: tr("删除").into(), bad: true, then: Then::Usual(at) }); }
            Press::Usual(at) => { s.edits.remove(&at); s.areas.remove(&at); self.sets_put(at, Value::Null); }
            Press::Pick(at) => self.sets_pick(at),
            Press::Add => s.add(),
            Press::Test(p, m) => if s.waits(&Ask::Test(p.clone(), m.clone())).is_none() { s.test(p, m); },
            Press::Refresh(p) => if s.waits(&Ask::Refresh(p.clone())).is_none() { s.refresh(p); },
            Press::Remove(g) => s.may(g),
            Press::Sure => match s.sure.take().map(|s| s.then) { Some(Then::Gone(g)) => s.remove(g), Some(Then::Usual(at)) => s.put(at, Value::Null), Some(Then::Close) => return self.sets_gone(), None => {} },
            Press::Unsure => s.sure = None,
            Press::Every(p) => s.every(p),
            Press::Again(l) => s.read(l, true),
            Press::Vendors => s.open(Sub::Vendors),
            Press::Tour => return self.guide_act(crate::guide::Press::Open, w),
            Press::File(false) => self.mi_file(),
            Press::File(true) => {
                let p = keep::settings();
                if !p.exists() && let Err(e) = p.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&p, look::reference())) { self.tell(tr!("无法保存：{}", e)); return; }
                self.outside(p);
            }
        }
        self.sets_ask();
        let _ = w;
    }
    /// Nothing that lies at the side stays there while this is open.
    fn unpeek(&mut self) { (self.peek, self.peek_at) = (false, None); }
    /// Closes the window. What was written is saved, and only what was to be added is asked about.
    pub(super) fn sets_close(&mut self) {
        if let Some(s) = &mut self.sets { s.leave(); }
        self.sets_ask();
        let Some(s) = &mut self.sets else { self.dialog = None; return };
        if s.is_unsaved() { s.sure = Some(crate::settings::Sure { title: tr("放弃未保存的内容？").into(), about: tr("关闭后，未保存的内容无法恢复。").into(), yes: tr("放弃").into(), bad: true, then: Then::Close }); } else { self.sets_gone(); }
    }
    fn sets_gone(&mut self) {
        if self.sets.is_none() { return; }
        (self.dialog, self.menu, self.focus) = (None, None, Focus::Say);
        // It's still seen for a moment, and what's pressed from now on is for what's under it.
        if let Some(i) = self.over.kids.iter().position(|e| e.key == "shade") { self.sets_seen.left = Some(Left { el: self.over.kids.remove(i), hot: std::mem::take(&mut self.hot), of: (self.size, self.k), sets: None }); }
        // What's still being saved may go wrong, and what's new is only used once it's saved.
        if let Some(s) = self.sets.as_mut().filter(|s| s.is_saving()) { s.shut = true; } else { self.sets_end(); }
    }
    /// Opens what mi reads its settings from.
    pub(super) fn mi_file(&mut self) { let p = crate::agent::home().join("config/config.toml"); if p.exists() { self.outside(p); } else { self.tell(tr!("{} 不存在", keep::short(&p.to_string_lossy()))); } }
    fn sets_end(&mut self) {
        let Some(s) = self.sets.take() else { return };
        // Whatever only wanted to know something needn't go on.
        for (n, (a, _)) in &s.asked { if matches!(a, Ask::Test(..) | Ask::Refresh(_) | Ask::List(List::Catalog)) { self.desk.never_mind(*n); } }
        if s.fresh {
            // The next session is to go by what was set.
            self.desk.renew();
            self.desk.bare = false;
            if self.is_home() { let (d, p) = self.at_home(); let p = if self.desk.presets.iter().any(|o| o.id == p) { p } else { String::new() }; self.preset = p.clone(); self.desk.begin(&d, &p); }
        }
        if let Some(l) = &mut self.sets_seen.left { l.sets = Some(s); }
    }
    /// A press on something there, before it's known whether it's let go of there too.
    pub(super) fn sets_down(&mut self, key: &str, a: Option<&Do>, at: (f32, f32), clicks: u32, extend: bool) -> bool { let took = self.sets_took(key, a, at, clicks, extend); self.sets_ask(); took }
    fn sets_took(&mut self, key: &str, a: Option<&Do>, (x, y): (f32, f32), clicks: u32, extend: bool) -> bool {
        let Some(s) = &mut self.sets else { return false };
        s.ring = false;
        let Some(Do::Set(Press::Field(at))) = a else {
            if s.typed.is_some() { s.leave(); }
            match a { Some(Do::Set(Press::Put(at, _))) if key.starts_with("seg-") => s.focus = at.key(), Some(Do::Nothing) | None => {} _ => s.focus = key.into() }
            return false;
        };
        if s.typed.as_ref() != Some(at) { s.leave(); }
        s.focus = at.key();
        s.begin(at, false);
        if s.areas.contains_key(at) { self.held = Some(Held::SetArea); self.queue.push(In::Down { x, y, clicks, extend }); return true; }
        let e = s.edits.get_mut(at).unwrap();
        if let Some(b) = self.over.find(&|e| e.key == at.key() + "-text").map(|f| f.byte_at(e, x)) { if clicks > 1 { e.set_selection(0, usize::MAX); } else { e.go(b, extend); } }
        self.held = Some(Held::Set);
        true
    }
    pub(super) fn sets_drag(&mut self, x: f32) {
        let Some(s) = &mut self.sets else { return };
        let Some(at) = &s.typed else { return };
        if let Some(e) = s.edits.get_mut(at) && let Some(b) = self.over.find(&|e| e.key == at.key() + "-text").map(|f| f.byte_at(e, x)) { e.go(b, true); }
    }
    pub(super) fn sets_wheel(&mut self, (x, y): (f32, f32), dy: f32, wheel: bool, end: bool) {
        let Some(s) = &mut self.sets else { return };
        if s.sure.is_some() { return; }
        for (at, a) in &mut s.areas { if a.scroll.most() > 0.0 && self.over.find(&|e| e.key == at.key() + "-area").is_some_and(|e| { let r = e.rect; x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] }) { return a.scroll.wheel(dy, wheel, end); } }
        let side = self.over.find(&|e| e.key == "set-list").is_some_and(|e| x < e.rect[0] + e.rect[2] && x >= e.rect[0] && y >= e.rect[1]);
        let nav = s.nav.most() > 0.0 && self.over.find(&|e| e.key == PAGES).is_some_and(|e| x < e.rect[0] + e.rect[2]);
        if nav { s.nav.wheel(dy, wheel, end); } else if side { s.side.wheel(dy, wheel, end); } else { s.scroll.wheel(dy, wheel, end); }
    }

    // ---------- Keys ----------

    /// All that can be pressed there, from the first to the last. Of several beside each other all of them are one, and what empties a field has a key of its own.
    fn sets_stops(&self) -> Vec<(String, Do)> {
        fn into(e: &El, v: &mut Vec<(String, Do)>) {
            if let Some(a) = e.action.as_ref().filter(|a| matches!(a, Do::Set(_) | Do::No | Do::Restart)) && !["seg-", "noat-"].iter().any(|k| e.key.starts_with(k)) && e.key != "shade" { v.push((e.key.clone(), a.clone())); }
            for k in &e.kids { into(k, v); }
        }
        let mut v = vec![];
        if let Some(e) = self.over.find(&|e| e.key == "sure").or_else(|| self.over.find(&|e| e.key == "dialog")) { into(e, &mut v); }
        // What sets something comes before what takes that back.
        let mut i = 1;
        while i < v.len() { if v[i - 1].0.starts_with("unat-") { v.swap(i - 1, i); i += 1; } i += 1; }
        v
    }
    /// The next one. With Tab all pages are one, and so is a list, which isn't left with the arrows until its end.
    fn sets_step(&mut self, by: isize, tab: bool) {
        let mut v = self.sets_stops();
        let Some(s) = &mut self.sets else { return };
        if v.is_empty() { return; }
        if tab { for k in ["page-", "one-"] { let on = if s.focus.starts_with(k) { s.focus.clone() } else if k == "page-" { format!("page-{:?}", s.page.unwrap_or(Topic::Common)) } else { format!("one-{}", s.looked().unwrap_or_default()) }; v.retain(|o| !o.0.starts_with(k) || o.0 == on); } }
        // What's found comes right after what's looked for, whatever else is between them.
        if !s.sought().is_empty() {
            let (at, find) = (s.focus.clone(), At::All.key());
            if let (Some(i), Some(f)) = (self.sets_begin(&v), v.iter().position(|o| o.0 == find)) { if by > 0 && at == find { return self.sets_focus(i, &v); } if by < 0 && at == v[i].0 { return self.sets_focus(f, &v); } }
        }
        let Some(s) = &mut self.sets else { return };
        let n = v.len() as isize;
        let i = match v.iter().position(|o| o.0 == s.focus) { Some(i) => (i as isize + by).rem_euclid(n), None if s.subs.is_empty() => (s.nth as isize).min(n - 1), None => return self.sets_first() } as usize;
        self.sets_focus(i, &v);
    }
    /// Where the first on the page itself is, after the pages, what's looked for and what closes it.
    fn sets_begin(&self, v: &[(String, Do)]) -> Option<usize> { let nav = self.over.find(&|e| e.key == NAV); v.iter().position(|o| o.1 != Do::No && nav.is_none_or(|n| n.find(&|e| e.key == o.0).is_none())) }
    fn sets_first(&mut self) { let v = self.sets_stops(); if let Some(i) = self.sets_begin(&v) { self.sets_focus(i, &v); } }
    /// The first after the last of these.
    fn sets_past(&mut self, of: impl Fn(&str) -> bool) { let v = self.sets_stops(); if let Some(i) = v.iter().rposition(|o| of(&o.0)).map(|i| i + 1).filter(|i| *i < v.len()) { self.sets_focus(i, &v); } }
    fn sets_focus(&mut self, i: usize, v: &[(String, Do)]) {
        let Some(s) = &mut self.sets else { return };
        s.leave();
        match &v[i].1 { Do::Set(Press::Field(at)) => s.begin(at, true), Do::Set(Press::Turn(p)) => s.turn(*p), Do::Set(Press::Show(o)) => s.show(o.clone()), _ => {} }
        (s.focus, s.nth, s.ring, s.seek) = (v[i].0.clone(), i, true, true);
    }
    /// From what's looked for to the page that's open, which is below that where all pages are. False if they aren't.
    fn sets_below(&mut self) -> bool {
        let v = self.sets_stops();
        let Some(s) = &mut self.sets else { return false };
        let on = format!("page-{:?}", s.page.unwrap_or(Topic::Common));
        let Some(i) = v.iter().position(|o| o.0 == on) else { return false };
        s.leave();
        (s.focus, s.nth, s.ring, s.seek) = (on, i, true, true);
        true
    }
    /// The next of several.
    fn sets_beside(&mut self, at: At, by: isize) {
        let v = self.options(&at);
        let i = self.option(&at).map_or(0, |i| (i as isize + by).clamp(0, v.len() as isize - 1) as usize);
        if self.option(&at) != Some(i) && let Some(o) = v.into_iter().nth(i) { self.sets_put(at, o.0); self.sets_ask(); }
    }
    pub(super) fn sets_key(&mut self, k: Key, m: Mods, p: &mut Painter, w: &mut Window) { self.sets_pressed(k, m, p, w); self.sets_ask(); }
    fn sets_pressed(&mut self, k: Key, m: Mods, p: &mut Painter, w: &mut Window) {
        let Some(s) = &mut self.sets else { return };
        if s.sure.is_some() {
            match k { Key::Escape => s.sure = None, Key::Tab | Key::Left | Key::Right => self.sets_step(if m.shift || k == Key::Left { -1 } else { 1 }, true), Key::Enter => { let no = s.focus == "sure-no"; self.sets_act(if no { Press::Unsure } else { Press::Sure }, w); } _ => {} }
            return;
        }
        match (&k, m.ctrl) {
            (Key::Command(','), _) => return self.sets_close(),
            (Key::Command('f'), _) => return self.sets_act(Press::Field(At::All), w),
            (Key::Tab, _) => return self.sets_step(if m.shift { -1 } else { 1 }, true),
            (Key::PageUp | Key::PageDown, _) if s.typed.as_ref().is_none_or(|t| !s.areas.contains_key(t)) => { let by = s.scroll.view * if k == Key::PageUp { -0.85 } else { 0.85 }; let at = s.scroll.at + by; return s.scroll.to(at); }
            _ => {}
        }
        if k == Key::Down && s.typed == Some(At::All) && s.sought().is_empty() && self.sets_below() { return; }
        let Some(s) = &mut self.sets else { return };
        if let Some(at) = s.typed.clone() {
            let area = s.areas.contains_key(&at);
            match (&k, m.ctrl) {
                (Key::Enter, true) | (Key::Command('s'), _) => return self.sets_act(Press::Save(at), w),
                (Key::Enter, false) if area => { if let Some(a) = s.areas.get_mut(&at) { a.typed("\n"); } return; }
                (Key::Enter, false) => {
                    // What's found first is as good as chosen.
                    if at == At::All { return self.sets_first(); }
                    if at == At::Here { return self.sets_step(1, false); }
                    return self.sets_act(Press::Save(at), w);
                }
                (Key::Escape, _) if area => { s.leave(); s.ring = true; return; }
                (Key::Escape, _) if s.edits.get(&at).is_some_and(|e| !e.text.is_empty()) && (matches!(at, At::All | At::Here) || s.differs(&at)) => { s.edits.remove(&at); s.came.retain(|c| c.0 != Ask::Put(at.clone())); s.begin(&at, true); s.scroll.to(0.0); return; }
                (Key::Escape, _) => { s.leave(); if at == At::All { s.focus = s.page.map_or(String::new(), |p| format!("page-{p:?}")); } s.ring = true; if s.is_flat() && at != At::All { return; } return self.sets_escape(); }
                (Key::Down, _) if at == At::All && !s.sought().is_empty() => return self.sets_first(),
                (Key::Up | Key::Down, _) if !area => return self.sets_step(if k == Key::Up { -1 } else { 1 }, false),
                (Key::Text(t), _) => { let t = t.clone(); return self.write(&t, true); }
                _ => {}
            }
            let did = if let Some(a) = s.areas.get_mut(&at) { a.press(p, &k, m) } else if let Some(e) = s.edits.get_mut(&at) { e.press(&k, m) } else { return };
            match did { Did::Copy(t) => w.copy_text(&t), Did::Cut(t) => { w.copy_text(&t); self.sets_wrote(); } Did::Paste => self.paste(w), Did::Typed => self.sets_wrote(), _ => {} }
            return;
        }
        let on = self.sets_stops();
        let Some(s) = &mut self.sets else { return };
        let now = on.iter().find(|o| o.0 == s.focus).map(|o| o.1.clone());
        let nav = s.focus.starts_with("page-");
        let in_list = |k: &str| k.starts_with("one-") || k == "set-new";
        let list = in_list(&s.focus);
        match k {
            Key::Escape => self.sets_escape(),
            Key::Up => self.sets_step(-1, false),
            Key::Down => self.sets_step(1, false),
            Key::Home => self.sets_focus(on.iter().position(|o| o.1 != Do::Set(Press::Field(At::All))).unwrap_or(0), &on),
            Key::End => self.sets_focus(on.len() - 1, &on),
            Key::Left | Key::Right => match now {
                Some(Do::Set(Press::Several(at))) => self.sets_beside(at, if k == Key::Left { -1 } else { 1 }),
                // From the pages into the one that's open, from its list to what's chosen there, and back.
                _ if k == Key::Right => if nav { self.sets_first(); } else if list { self.sets_past(in_list); },
                _ => { let to = if list || !s.split || s.looked().is_none() { format!("page-{:?}", s.page.unwrap_or(Topic::Common)) } else { format!("one-{}", s.looked().unwrap_or_default()) }; if let Some(i) = on.iter().position(|o| o.0 == to || to.starts_with("page-") && o.0 == "at-Page") { (s.focus, s.nth, s.ring, s.seek) = (on[i].0.clone(), i, true, true); } }
            },
            Key::Enter if list && s.split => self.sets_past(in_list),
            Key::Enter | Key::Text(_) if k == Key::Enter || k == Key::Text(" ".into()) => { if let Some(a) = now { s.ring = true; match a { Do::Set(Press::Several(at)) => { let n = self.options(&at).len(); let i = self.option(&at).map_or(0, |i| (i + 1) % n.max(1)); if let Some(o) = self.options(&at).into_iter().nth(i) { self.sets_put(at, o.0); self.sets_ask(); } } Do::No => self.sets_close(), a => self.act(a, w) } } }
            // Whatever is typed is looked for.
            Key::Text(t) => if let Some(at) = s.looks() { s.begin(&at, false); s.focus = at.key(); self.write(&t, true); },
            _ => {}
        }
    }
    /// One step back: from what was looked for, to the page, and out of the window.
    fn sets_escape(&mut self) {
        let Some(s) = &mut self.sets else { return };
        if !s.sought().is_empty() { s.edits.remove(&At::All); s.scroll.to(0.0); return; }
        let was = s.sub().map(|s| match s { Sub::Provider(p) => format!("one-{p}"), Sub::Preset(p) => format!("one-{p}"), Sub::Model(_, m) => format!("model-{m}"), _ => String::new() });
        if s.is_flat() { return self.sets_close(); }
        if s.back() { s.focus = was.unwrap_or_default(); return; }
        self.sets_close();
    }
    /// Something there has been written.
    pub(super) fn sets_wrote(&mut self) {
        let Some(s) = &mut self.sets else { return };
        if matches!(s.typed, Some(At::All | At::Here)) { s.scroll.to(0.0); }
        // What was wrong with it may be right by now.
        if let Some(at) = s.typed.clone() { s.came.retain(|c| c.0 != Ask::Put(at.clone())); }
        if s.typed == Some(At::All) && !s.sought().is_empty() { s.read_rest(); self.sets_ask(); }
    }

    // ---------- Drawing ----------

    /// Has it come, or go. True while it's on its way. Whatever else is asked over the rest takes its place at once, and gives it back the same way.
    pub(super) fn sets_moves(&mut self, dt: f32) -> bool {
        let (on, m) = (self.in_sets(), self.set.nums.motion);
        let other = self.dialog.is_some() && !on;
        let once = std::mem::replace(&mut self.sets_seen.other, other) || other || m <= 0.0;
        if self.sets_seen.swell.end() != on || once { self.sets_seen.swell.turn(on, once); } else { self.sets_seen.swell.step(dt / m); }
        if on || !self.sets_seen.swell.moving() { self.sets_seen.left = None; }
        self.sets_seen.swell.moving()
    }
    /// What's left of it after it was closed, as it was last seen.
    pub(super) fn sets_leaves(&mut self, p: &mut Painter) {
        if self.sets_seen.swell.end() { return; }
        let Some(mut l) = self.sets_seen.left.take().filter(|l| l.of == (self.size, self.k)) else { return };
        let from = p.quads.len();
        l.el.paint(p, self.k, &l.hot, false);
        // While something is still being saved it isn't let go of.
        if let Some(s) = l.sets.as_mut() { self.sets_paint(p, from, s, &l.el); } else if let Some(mut s) = self.sets.take() { self.sets_paint(p, from, &mut s, &l.el); self.sets = Some(s); }
        self.sets_swells(p, from..p.quads.len(), true);
        self.sets_seen.left = Some(l);
    }
    /// It was closed, and there's something left of it to be seen.
    pub fn sets_go(&self) -> bool { self.sets_seen.left.is_some() }
    /// Has this part of the frame as large and as clear as all of it is now. If it begins with what darkens the window around it, that stays as large as it is.
    pub(super) fn sets_swells(&self, p: &mut Painter, mut part: std::ops::Range<usize>, shade: bool) {
        let look = self.sets_seen.swell.look();
        if look == (1.0, 1.0) || part.is_empty() { return; }
        if shade { dim(&mut p.quads[part.start], look.1); part.start += 1; }
        swell(&mut p.quads[part], look, [self.size.0 * self.k, self.size.1 * self.k]);
    }
    /// What has to be there before it's laid out.
    pub(super) fn sets_ready(&mut self) {
        // Something else was asked in between.
        if self.sets.as_ref().is_some_and(|s| !s.shut) && self.dialog.is_none() { self.dialog = Some(Dialog::Settings); }
        let split = self.sets_shape(self.size.0, self.size.1).split;
        let on = self.focused && self.in_sets() && self.menu.as_ref().is_none_or(|m| m.find.is_none());
        let Some(s) = &mut self.sets else { return };
        if self.menu.is_none() { s.picks = None; }
        let mut long: Vec<At> = s.lite.as_ref().and_then(|l| l["items"].as_array()).into_iter().flatten().filter(|i| i["kind"] == "multiline").map(|i| At::Lite(said(&i["key"]))).collect();
        if s.prompt.is_some() { long.push(At::Prompt); }
        for at in long { if !s.areas.contains_key(&at) { let mut a = Area::default(); a.set(&s.now(&at)); s.areas.insert(at, a); } }
        s.split = split;
        let on = on && s.sure.is_none();
        for (at, e) in &mut s.edits { e.focused = on && s.typed.as_ref() == Some(at); }
        for (at, a) in &mut s.areas { a.edit.focused = on && s.typed.as_ref() == Some(at); }
    }
    /// What isn't a box, over what was drawn from `from` on: fields of several lines, and around what has the keys. Says where the caret is, and when it has to be drawn again.
    pub(super) fn sets_drawn(&mut self, p: &mut Painter, from: usize) -> (Option<[f32; 4]>, Option<Duration>) {
        if !self.in_sets() { return (None, None); }
        let (Some(mut s), over) = (self.sets.take(), std::mem::replace(&mut self.over, qingqi::el::el())) else { return (None, None) };
        let r = self.sets_paint(p, from, &mut s, &over);
        (self.sets, self.over) = (Some(s), over);
        r
    }
    fn sets_paint(&self, p: &mut Painter, from: usize, s: &mut Settings, over: &El) -> (Option<[f32; 4]>, Option<Duration>) {
        let (k, l, letters) = (self.k, &self.look, self.letters());
        let (ink, ring) = (Ink { text: self.tone.ink, hint: self.tone.faint, select: self.tone.select }, self.tone.link);
        let (mut caret, mut again) = (None, None);
        let page = over.find(&|e| e.key == "set-page");
        let within = page.map(|e| e.rect);
        if let Some(e) = page {
            s.scroll.fit(e.rect[3], e.content);
            // Where the long list begins is known only now.
            if let Some(r) = over.find(&|e| e.key == "set-long").map(|r| r.rect[1] - e.rect[1] + e.scroll.unwrap_or(0.0)) && (r - s.top).abs() > 1.0 { s.top = r; again = Some(Duration::ZERO); }
            if s.scroll.glide() { again = Some(Duration::ZERO); }
        }
        let pages = over.find(&|e| e.key == PAGES);
        if let Some(e) = pages {
            let (was, page) = (s.nav.at, s.page.unwrap_or(Topic::Common));
            s.nav.fit(e.rect[3], e.content);
            // The one that's open is in sight, unless the user has gone elsewhere since.
            if (s.nav_of != Some((page, e.rect[3])) || s.seek && s.focus.starts_with("page-")) && let Some(r) = e.find(&|e| e.key == format!("page-{page:?}")).map(|e| e.rect) { s.nav.show(r[1] - e.rect[1] + was, r[3], 8.0); }
            s.nav_of = Some((page, e.rect[3]));
            if s.nav.glide() || s.nav.at != was { again = Some(Duration::ZERO); }
            fade_in(&mut p.quads[from..], e.rect.map(|v| v * k), &s.nav, k);
        }
        if let Some(e) = over.find(&|e| e.key == "set-list") {
            s.side.fit(e.rect[3], e.content);
            if s.side.glide() { again = Some(Duration::ZERO); }
            fade_in(&mut p.quads[from..], e.rect.map(|v| v * k), &s.side, k);
        }
        let clip = p.clip;
        let cut = |r: [f32; 4]| [clip[0].max(r[0] * k), clip[1].max(r[1] * k), clip[2].min((r[0] + r[2]) * k), clip[3].min((r[1] + r[3]) * k)];
        // While something is asked, their text is one of the boxes, below that.
        for (at, a) in s.areas.iter_mut().filter(|_| s.sure.is_none()) {
            let Some(r) = over.find(&|e| e.key == at.key() + "-area").map(|e| e.rect) else { continue };
            a.fit(p, k, r[2], letters);
            if let Some(w) = within { p.clip = cut(w); }
            let c = a.paint(p, r, &ink, if *at == At::Prompt { tr("未填写") } else { tr("不设") });
            p.clip = clip;
            if a.edit.focused { caret = Some(c); }
            if a.scroll.glide() { again = Some(Duration::ZERO); }
        }
        if let Some(w) = within {
            // What's large isn't cut off, but goes on.
            let large: Vec<(usize, u8)> = p.quads.iter().enumerate().skip(from).filter(|(_, q)| q.rect[3] > 90.0 * k).map(|(i, q)| (i, q.color[3])).collect();
            fade_in(&mut p.quads[from..], w.map(|v| v * k), &s.scroll, k);
            for (i, a) in large { p.quads[i].color[3] = a; }
        }
        if s.ring && s.typed.is_none() && self.menu.is_none() && s.sure.is_none() == !s.focus.starts_with("sure") && let Some(r) = over.find(&|e| e.key == s.focus).map(|e| e.rect) {
            if let Some(e) = [page, pages].into_iter().flatten().find(|e| e.find(&|e| e.key == s.focus).is_some()) { p.clip = cut(e.rect); }
            let q = [r[0] * k, r[1] * k, r[2] * k, r[3] * k].map(f32::round);
            p.outline(q, l.r10.min(r[3] / 2.0) * k, (1.6 * k).round().max(1.0), ring);
            p.clip = clip;
        }
        if std::mem::take(&mut s.seek) && let (Some(w), Some(r)) = (within, over.find(&|e| e.key == "set-page").and_then(|e| e.find(&|e| e.key == s.focus)).map(|e| e.rect)) {
            let was = s.scroll.at;
            s.scroll.show(r[1] - w[1] + was, r[3], 28.0);
            if s.scroll.at != was { again = Some(Duration::ZERO); }
        }
        // What takes a while says so, though not at once.
        for (_, since) in s.asked.values() { if let Some(d) = LATE.checked_sub(since.elapsed()) { again = Some(again.map_or(d, |a: Duration| a.min(d))); } }
        (caret, again)
    }
    /// It's been asked for so long that this has to be seen.
    pub(super) fn sets_waits(&self, a: &Ask) -> bool { self.sets.as_ref().and_then(|s| s.waits(a)).is_some_and(|t| t.elapsed() >= LATE) }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shown(s: &mut App, p: &mut Painter) { let (sh, k) = (s.shape(0.0), s.k); let mut e: El = qingqi::el::el().size(s.size.0, s.size.1).child(s.settings(&Shape { w: s.size.0, h: s.size.1, ..sh })); e.layout(p, k, [0.0, 0.0, s.size.0, s.size.1]); s.over = e; }
    fn open(size: (f32, f32)) -> (App, Painter) {
        let (mut s, mut p) = (crate::app::app(), Painter::new("sans"));
        s.size = size;
        s.sets = Some(Box::new(Settings::new(json!({"settings": 1, "models": 2, "presets": 3}))));
        s.sets.as_mut().unwrap().turn(Topic::Common);
        s.dialog = Some(Dialog::Settings);
        shown(&mut s, &mut p);
        (s, p)
    }
    #[test]
    fn what_is_around_it_covers_the_window_at_every_scale() {
        qingqi::design::set_motion(true);
        for k in [1.0f32, 1.1, 1.2, 1.25, 1.5, 1.7, 1.75] { for (w, h) in [(1704.0, 906.0), (1301.0, 901.0), (1707.0, 1067.0)] {
            let (mut s, mut p) = open((w / k, h / k));
            s.k = k;
            shown(&mut s, &mut p);
            while s.sets_moves(0.016) {}
            s.sets_close();
            s.sets_moves(0.016);
            p.begin(w, h);
            s.sets_leaves(&mut p);
            assert_eq!(p.quads[0].rect, [0.0, 0.0, w, h], "{k}");
            // The window itself does get smaller.
            assert!(p.quads[1].rect[0] > 0.0);
        } }
    }
    #[test]
    fn what_is_found_is_right_after_what_is_looked_for() {
        for size in [(1300.0, 900.0), (420.0, 600.0)] {
            let (mut s, mut p) = open(size);
            let set = s.sets.as_mut().unwrap();
            set.begin(&At::All, true);
            set.edits.get_mut(&At::All).unwrap().insert("Git");
            set.focus = At::All.key();
            shown(&mut s, &mut p);
            let first = At::Git("unstaged").key();
            for tab in [true, false] { for (by, at) in [(1, first.clone()), (-1, At::All.key())] { s.sets_step(by, tab); assert_eq!(s.sets.as_ref().unwrap().focus, at, "{size:?} {tab} {by}"); } }
        }
    }
    #[test]
    fn the_pages_scroll_where_they_have_no_room() {
        let (mut s, mut p) = open((800.0, 362.0));
        let mut see = |s: &mut App, page: Topic| {
            s.sets.as_mut().unwrap().turn(page);
            for _ in 0..3 { shown(s, &mut p); s.sets_drawn(&mut p, 0); }
            let at = |k: &str| s.over.find(&|e| e.key == k).unwrap().rect;
            let (r, above, below) = (at(&format!("page-{page:?}")), at(&At::All.key()), at("file-lite"));
            assert!(r[1] >= above[1] + above[3] && r[1] + r[3] <= below[1], "{page:?} {r:?} {above:?} {below:?}");
            (above, below)
        };
        let fixed = see(&mut s, Topic::Common);
        for page in [Topic::Git, Topic::Models, Topic::Web, Topic::Common] { assert_eq!(see(&mut s, page), fixed); }
    }
    #[test]
    fn it_takes_nothing_any_more_once_it_closes() {
        qingqi::design::set_motion(true);
        let (mut s, mut p) = (crate::app::app(), Painter::new("sans"));
        s.size = (1300.0, 900.0);
        let begin = |s: &mut App| { s.sets = Some(Box::new(Settings::new(json!({})))); s.sets.as_mut().unwrap().turn(Topic::Common); s.dialog = Some(Dialog::Settings); };
        begin(&mut s);
        assert!(s.sets_moves(0.016));
        shown(&mut s, &mut p);
        while s.sets_moves(0.016) {}
        assert_eq!(s.hit(10.0, 890.0).map(|e| e.key.as_str()), Some("shade"));
        s.sets_close();
        // What's under it is there at once, while it's still seen.
        assert!(s.dialog.is_none() && s.sets.is_none() && s.hit(10.0, 890.0).is_none() && s.hit(650.0, 450.0).is_none());
        assert!(s.sets_moves(0.016));
        p.begin(1300.0, 900.0);
        s.sets_leaves(&mut p);
        let n = p.quads.len();
        assert!(n > 20 && p.quads[0].rect == [0.0, 0.0, 1300.0, 900.0]);
        // Wanted again meanwhile, it's only there once.
        begin(&mut s);
        assert!(s.sets_moves(0.016) && s.sets_seen.left.is_none());
        shown(&mut s, &mut p);
        s.sets_close();
        let mut steps = 0;
        while s.sets_moves(0.016) { steps += 1; assert!(steps < 12); }
        assert!(s.sets_seen.left.is_none());
        // Nothing is left of it where something else takes its place, or nothing moves.
        begin(&mut s); while s.sets_moves(0.016) {} shown(&mut s, &mut p);
        s.sets_close(); s.dialog = Some(Dialog::Help);
        assert!(!s.sets_moves(0.016) && s.sets_seen.left.is_none());
        s.dialog = None; s.sets_moves(0.016);
        qingqi::design::set_motion(false);
        begin(&mut s);
        assert!(!s.sets_moves(0.016));
        shown(&mut s, &mut p);
        s.sets_close();
        assert!(!s.sets_moves(0.016) && s.sets_seen.left.is_none());
    }
    #[test]
    fn what_is_not_saved_is_asked_about_before_it_goes() {
        let (mut s, mut p) = (crate::app::app(), Painter::new("sans"));
        s.size = (1300.0, 900.0);
        let mut set = Settings::new(json!({"models": 2}));
        set.turn(Topic::Models); set.open(Sub::Vendor(None));
        set.begin(&At::New(Of::Id), true); set.edits.get_mut(&At::New(Of::Id)).unwrap().insert("relay");
        (s.sets, s.dialog) = (Some(Box::new(set)), Some(Dialog::Settings));
        shown(&mut s, &mut p);
        s.sets_close();
        assert!(s.in_sets() && s.sets.as_ref().unwrap().sure.is_some() && s.sets_seen.left.is_none());
    }
    #[test]
    fn presets_are_in_a_list_however_few_there_are() {
        let (mut s, at) = (crate::app::app(), At::Lite("sessions.default".into()));
        let mut set = Settings::new(json!({"settings": 1}));
        set.lite = Some(json!({"items": [{"key": "sessions.default", "value": "a", "default": "a", "choices": [{"value": "a", "label": "甲"}, {"value": "b", "label": "只读 1"}]}]}));
        s.sets = Some(Box::new(set));
        let says = |v: Vec<Row>| v.into_iter().map(|r| match r { Row::Do(e) => { assert!(matches!(e.cmd, Cmd::Set(Press::Put(..)))); e.label } Row::Head(h) => format!("[{h}]"), _ => String::new() }).collect::<Vec<_>>().join(" ");
        assert!(App::varies(&at) && App::varies(&At::Own("browser")) && !App::varies(&At::Own("language")) && App::beside_each(&s.options(&at)));
        // What's looked for is in the names, and not which one of the list it is.
        assert_eq!((says(s.sets_rows(&at, "")), says(s.sets_rows(&at, "1")), says(s.sets_rows(&at, "0"))), ("甲 只读 1".into(), "只读 1".into(), "[无匹配项]".into()));
    }
}
