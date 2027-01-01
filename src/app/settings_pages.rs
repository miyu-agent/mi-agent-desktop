//! What's on the pages of the window for settings. They're in the order that mi's own program for its settings has them, and what only this program has is where it belongs among that, or on the last one.

use qingqi::el::{self, Cut, col, row, text};
use serde_json::Value;

use super::settings_view::{IN, Line, Parts, s};
use super::*;
use crate::settings::{Ask, At, Can, FEW, GIT, Gone, LITE, List, OWN, Of, Own, Press, Provider, SEEK, Settings, Sub, TIERS, TONGUE, Topic, Val, has, place, said, told};
use crate::signs::Sign;
use crate::words::{tr, tr_as, zh};

/// So many models are found by what's looked for everywhere.
const FOUND: usize = 30;
/// How wide a number is with what it counts, and a list to choose a model from.
const COUNT: f32 = 92.0;
const PICK: f32 = 300.0;

/// A line of the list of models: whose the next ones are, or one of them.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Shown<'a> { Maker(&'a str), Model(usize) }
/// Who made a model, as many providers put that in front of its name.
fn maker(id: &str) -> Option<&str> { id.split_once('/').map(|m| m.0) }
/// The models that are looked for, those of one maker below its name if there are several.
fn by_maker<'a>(p: &'a Provider, find: &str) -> Vec<Shown<'a>> {
    let v = p.models.iter().enumerate().filter(|(_, m)| find.is_empty() || has(find, &[&m.id, &m.name]));
    let mut of: Vec<(&str, Vec<usize>)> = vec![];
    for (i, m) in v { let k = maker(&m.id).unwrap_or(""); match of.iter_mut().find(|o| o.0 == k) { Some(o) => o.1.push(i), None => of.push((k, vec![i])) } }
    // Those of nobody in particular are first, as they'd be below somebody else otherwise.
    of.sort_by_key(|o| !o.0.is_empty());
    let heads = of.len() > 1;
    of.into_iter().flat_map(|(k, v)| (heads && !k.is_empty()).then_some(Shown::Maker(k)).into_iter().chain(v.into_iter().map(Shown::Model))).collect()
}

impl App {
    pub(super) fn set_page(&self, set: &Settings, page: Topic, p: Parts) -> El {
        let w = p.page - 2.0 * super::settings_view::OUT;
        if !set.knows(page) { return self.set_whole(set, self.set_unknown()); }
        match page {
            Topic::Models => {
                let tabs = row().w_full().px(super::settings_view::OUT + IN).pb(10.0).child(self.set_choice(&At::Tab, w));
                let body = if set.tab > 0 { self.set_whole(set, self.set_defaults(set, w)) } else { self.set_vendors(set, p.split) };
                col().w_full().child(tabs).child(body.grow(1.0))
            }
            Topic::Presets => self.set_presets(set, p.split),
            _ => { let mut v = self.set_plain(set, page, w); if p.slim && page == Topic::Common { v.push(col().w_full().pt(16.0).children(self.set_files())); } self.set_whole(set, v) }
        }
    }

    // ---------- Those that are lines ----------

    /// One of this program's own.
    fn set_own(&self, set: &Settings, at: At, o: &Own, w: f32) -> Line {
        let (now, label, mut help) = (self.own_now(o.name), tr(o.label), tr(o.help));
        // Somebody has set mi's own to another one.
        if o.name == "language" { let its = set.value(TONGUE).map_or(String::new(), said); if !its.is_empty() && its != "auto" && now != "system" && now != *its { help = tr("mi 使用的语言不同，重新选择后同步"); } }
        if o.name == "browser" && crate::web::find("auto").is_none() { help = tr("未找到 Chrome 或 Chromium"); }
        let what = match o.can { Can::Switch => self.set_switch(&at, label, now == true), Can::One(_) | Can::Browser | Can::Search => self.set_choice(&at, w), Can::Count(u) => self.set_field(set, &at, "", None, tr(u)).w(COUNT) };
        let usual = (!self.own_usual(o.name)).then(String::new);
        let mut el = self.set_row(set, (label, help, ""), Some(&at), usual, what, w);
        if matches!(o.can, Can::Search) && now == "own" { el = col().w_full().child(el).child(self.set_form(set, tr("搜索网址"), &At::Own(SEEK), None, self.set_field(set, &At::Own(SEEK), "https://example.com/?q=%s", None, "")).pb(6.0)); }
        Line { group: tr(o.group).into(), words: [label, tr(o.help), o.name].join("\n"), el }
    }
    /// One of mi's, by what it says of it.
    fn set_item(&self, set: &Settings, i: &Value, w: f32) -> Line {
        let key = s(&i["key"]);
        let at = At::Lite(key.into());
        let here = LITE.iter().find(|l| key.starts_with(l.0));
        let or = |a: Option<&'static str>, b: &str| a.filter(|a| !a.is_empty()).map_or(b.to_owned(), |a| tr(a).to_owned());
        let (group, label, help, all) = (or(here.map(|l| l.2), s(&i["groupLabel"])), or(here.map(|l| l.3), s(&i["label"])), or(here.map(|l| l.4), s(&i["help"]).trim_end_matches(['。', '.'])), s(&i["help"]));
        let now = set.value(key).cloned().unwrap_or_default();
        let name = |v: &Value| i["choices"].as_array().into_iter().flatten().find(|c| c["value"] == *v).map_or_else(|| said(v), |c| said(&c["label"]));
        let usual = (now != i["default"] && !now.is_null()).then(|| name(&i["default"]));
        let kind = s(&i["kind"]);
        let head = (label.as_str(), help.as_str(), all);
        let el = match kind {
            // On or off, which it says in words.
            "choice" if i["choices"].as_array().is_some_and(|c| c.iter().all(|c| matches!(s(&c["value"]), "true" | "false"))) => self.set_row(set, head, Some(&at), usual, self.set_switch(&at, &label, now == "true"), w),
            "choice" => self.set_row(set, head, Some(&at), usual, self.set_choice(&at, w), w),
            // On or off, for a mi that has such ones.
            "switch" => self.set_row(set, head, Some(&at), usual, self.set_switch(&at, &label, now == true), w),
            "multiline" => col().w_full().child(self.set_row(set, head, Some(&at), usual, el::el(), w)).child(col().w_full().px(IN).pb(8.0).child(self.set_text(set, &at).h(104.0))),
            "duration" => self.set_row(set, head, Some(&at), usual, row().gap(6.0).child(self.set_field(set, &at, "", None, "").w(64.0)).child(self.set_pick(&At::Unit(key.into())).w(96.0)), w),
            "int" => self.set_row(set, head, Some(&at), usual, self.set_field(set, &at, "", None, if key == "compaction.line" { "%" } else { "" }).w(COUNT), w),
            _ => self.set_row(set, head, Some(&at), usual, self.set_field(set, &at, tr("不设"), None, "").w(200.0f32.min(w * 0.45)), w),
        };
        Line { words: [label.as_str(), all, &group, key].join("\n"), group, el }
    }
    /// What can be found on a page.
    fn set_lines(&self, set: &Settings, page: Topic, w: f32) -> Vec<Line> {
        // The language is one for both.
        let items = |p: Topic| set.items().filter(move |i| place(s(&i["key"])) == p && i["key"] != TONGUE).map(|i| self.set_item(set, i, w));
        let of = |v: &Option<Value>, k: &str| v.as_ref().and_then(|v| v[k].as_array().cloned()).unwrap_or_default();
        let one = |group: &str, i: &Value, at: At| { let on = set.hope(&at).map_or(i["on"] == true, |h| *h == true); Line { group: group.into(), words: [s(&i["shown"]), s(&i["name"]), s(&i["summary"]), told(i).unwrap_or("")].join("\n"), el: self.set_row(set, (s(&i["shown"]), told(i).unwrap_or(s(&i["summary"])), ""), Some(&at), None, self.set_switch(&at, s(&i["shown"]), on), w) } };
        match page {
            Topic::Common => {
                let mut v: Vec<Line> = OWN.iter().filter(|o| o.page == page).map(|o| self.set_own(set, At::Own(o.name), o, w)).chain(items(page)).collect();
                // Groups with the same name are one, wherever they come from.
                let mut names: Vec<String> = vec![];
                for l in &v { if !names.contains(&l.group) { names.push(l.group.clone()); } }
                // Here all of it can be asked only if mi can be at all.
                if crate::guide::Guide::can(&set.can) { let i = v.iter().take_while(|l| l.group.is_empty()).count(); let e = self.set_button(tr("重新打开引导"), "guide-again", Press::Tour); v.insert(i, Line { group: String::new(), words: tr("首次引导").into(), el: self.set_row(set, (tr("首次引导"), tr("重新设置供应商、提示词、用户身份和预设，已有内容保留"), ""), None, None, e, w) }); }
                v.sort_by_key(|l| names.iter().position(|n| *n == l.group));
                // A heading for one switch, and another one for the next, would be more than there is.
                let both = [Topic::Tools, Topic::Skills].iter().all(|p| set.is_lone(*p));
                for p in [Topic::Tools, Topic::Skills] { if set.is_lone(p) { v.extend(self.set_lines(set, p, w).into_iter().map(|l| if both { Line { group: tr("工具和技能").into(), ..l } } else { l })); } }
                v
            }
            Topic::Look => OWN.iter().filter(|o| o.page == page).map(|o| self.set_own(set, At::Own(o.name), o, w)).collect(),
            Topic::Desk => OWN.iter().filter(|o| o.page == page).map(|o| self.set_own(set, At::Own(o.name), o, w)).chain(GIT.iter().map(|o| self.set_own(set, At::Git(o.name), o, w))).collect(),
            Topic::Prompt => items(page).collect(),
            Topic::Tools => of(&set.tools, "tools").iter().map(|i| one(tr("工具"), i, At::Tool(said(&i["name"])))).chain(items(page)).collect(),
            Topic::Skills => items(page).map(|l| Line { group: tr("技能").into(), ..l }).chain(of(&set.skills, "skills").iter().map(|i| one(tr("技能"), i, At::Skill(said(&i["name"]))))).collect(),
            Topic::Models => self.set_models(set, w),
            Topic::Presets => set.presets.iter().flat_map(|p| p["presets"].as_array().into_iter().flatten()).map(|i| Line { group: String::new(), words: s(&i["name"]).into(), el: self.set_way(format!("found-{}", s(&i["id"])), s(&i["name"]), "", Press::Open(Sub::Preset(said(&i["id"])))) }).collect(),
        }
    }
    /// Which models are used by themselves, and by a name for how able they are.
    fn set_models(&self, set: &Settings, w: f32) -> Vec<Line> {
        if set.providers.is_none() { return vec![]; }
        let tiers = set.tiers.iter().flat_map(|_| TIERS.iter().enumerate().map(|(i, t)| (At::Tier(i), tr(t.1), tr([zh!("能力最强，AI 可指定子代理使用"), zh!("能力和费用适中，AI 可指定子代理使用"), zh!("速度最快、费用最低，AI 可指定子代理使用")][i]))));
        [(At::Chat, tr("默认对话模型"), tr("新会话使用的模型")), (At::Sight, tr("默认多模态模型"), tr("对话模型不支持多模态时使用"))].into_iter().chain(tiers).map(|(at, label, help)| {
            let now = set.now(&at);
            let tier = TIERS.iter().any(|t| t.0 == now);
            // It can't be chosen in the list, as mi doesn't take it from here.
            let help = if set.is_lost(&at) { if matches!(at, At::Tier(_)) { tr("默认模型正在使用此分级，请选择模型或更换默认模型") } else { tr("此分级未设置模型，请重新选择") } } else if set.is_shared(&at) { tr("来自系统共用，修改后保存到 mi 的配置") } else if tier && set.tiers.is_none() { tr("模型分级，改用其他模型后无法在此处恢复") } else { help };
            let usual = ((at != At::Chat || set.tiers.is_some()) && !now.is_empty() && !set.is_shared(&at)).then(|| tr("未设置").to_owned());
            Line { group: String::new(), words: format!("{label}\n{help}\n{now}"), el: self.set_row(set, (label, help, ""), Some(&at), usual, self.set_list(&at, &self.set_called(set, &now)).w(PICK.min(w * 0.5)), w) }
        }).collect()
    }
    /// What a chosen model is called. Of a tier, that's also the one that's behind it.
    fn set_called(&self, set: &Settings, id: &str) -> String {
        let Some(t) = TIERS.iter().find(|t| t.0 == id) else { return set.called(id) };
        // mi may tell which one that is. Else it's known from what can be chosen in a session.
        if let Some(v) = &set.tiers { let m = &v[TIERS.iter().position(|o| o.0 == t.0).unwrap_or(0)]; return format!("@{}{}{}", tr(t.1), say::SEP, if m.is_empty() { tr("未设置").to_owned() } else { set.called(m) }); }
        let own = self.desk.sessions.iter().flat_map(|s| &s.model.all).find(|m| m.0 == id).map(|m| m.2.rsplit('/').next().unwrap_or_default().to_owned()).unwrap_or_default();
        format!("@{}{}", tr(t.1), if own.is_empty() { own } else { format!("{}{own}", say::SEP) })
    }
    fn set_defaults(&self, set: &Settings, w: f32) -> Vec<El> {
        if set.providers.is_none() { return self.set_read(set, List::Providers); }
        let tiers = set.tab == 2;
        let mut v = self.set_groups(self.set_models(set, w).into_iter().enumerate().filter(|(i, _)| (*i > 1) == tiers).map(|l| l.1).collect(), true);
        // Until mi lets it be done here, it's said where that is.
        if set.tiers.is_none() { v.push(self.set_hint(tr("模型分级请在 mi 的 /config 中设置")).pt(10.0)); }
        v
    }
    fn set_plain(&self, set: &Settings, page: Topic, w: f32) -> Vec<El> {
        let mut v = self.set_lines(set, page, w);
        // A page that's named like its only group doesn't say that twice.
        if page != Topic::Prompt && v.windows(2).all(|v| v[0].group == v[1].group) { for l in &mut v { l.group.clear(); } }
        let mut out = self.set_groups(v, page != Topic::Prompt);
        // What a switch does is the same for all of them.
        if page == Topic::Skills && set.skills.is_some() { out.insert(0, self.set_hint(tr("关闭的技能不再向 AI 提供，文件仍然保留")).pb(6.0)); }
        if page == Topic::Prompt { out = self.set_prompt(set).into_iter().chain(out).collect(); }
        if page == Topic::Common && !set.knows(Topic::Prompt) { out.push(el::el().h(14.0)); out.extend(self.set_unknown()); }
        if matches!(page, Topic::Common | Topic::Prompt) {
            // Without them there's not much here, but it's said only once.
            if set.lite.is_none() && set.came(&Ask::List(List::Lite)).is_some() && (page == Topic::Common || set.prompt.is_some()) { out.push(el::el().h(14.0)); out.extend(self.set_read(set, List::Lite)); }
            if let Some(b) = set.lite.as_ref().and_then(|l| l["broken"].as_str()) { out.insert(0, self.set_wrong(b, false)); }
        }
        if page == Topic::Common { for i in set.lite.iter().flat_map(|l| l["ignored"].as_array().into_iter().flatten()) { out.push(self.set_wrong(s(i), true)); } }
        if page == Topic::Skills || page == Topic::Common && set.is_lone(Topic::Skills) { for i in set.skills.iter().flat_map(|v| v["broken"].as_array().into_iter().flatten()) { out.push(self.set_wrong(s(i), true)); } }
        out
    }
    fn set_prompt(&self, set: &Settings) -> Vec<El> {
        let Some((_, none)) = &set.prompt else { return self.set_read(set, List::Prompt) };
        let usual = (!none).then(String::new);
        vec![self.set_head(tr("AI 提示词"), true), col().w_full().px(IN).child(self.set_text(set, &At::Prompt).h(190.0)), self.set_after(set, &At::Prompt, tr("每次对话开始时发送给 AI。修改后，已有会话的缓存将失效一次。"), usual)]
    }
    /// What's looked for, from all pages.
    pub(super) fn set_found(&self, set: &Settings, find: &str, w: f32) -> Vec<El> {
        let mut v = vec![];
        for (p, _, name) in crate::settings::TOPICS {
            let name = tr_as(name, "page");
            if !set.knows(p) || set.is_lone(p) { continue; }
            v.extend(self.set_lines(set, p, w).into_iter().filter(|l| has(find, &[&l.words, name, &l.group])).map(|l| Line { group: name.into(), ..l }));
            if p == Topic::Models {
                v.extend(set.providers.iter().flatten().filter(|p| has(find, &[&p.name, &p.id, &p.url])).map(|p| Line { group: name.into(), words: String::new(), el: self.set_way(format!("found-{}", p.id), &p.name, tr("供应商"), Press::Open(Sub::Provider(p.id.clone()))) }));
                v.extend(set.providers.iter().flatten().flat_map(|p| p.models.iter().map(move |m| (p, m))).filter(|(p, m)| has(find, &[&m.id, &m.name, &p.name])).take(FOUND).map(|(p, m)| Line { group: name.into(), words: String::new(), el: self.set_way(format!("found-{}/{}", p.id, m.id), &m.name, &p.name, Press::Open(Sub::Model(p.id.clone(), m.id.to_string()))) }));
            }
            if p == Topic::Prompt && has(find, &[name, tr("AI 提示词")]) { v.push(Line { group: name.into(), words: String::new(), el: self.set_way("found-prompt".into(), tr("AI 提示词"), "", Press::Turn(p)) }); }
        }
        if v.is_empty() { return vec![row().w_full().h(80.0).center().child(self.t(if set.asked.is_empty() { tr("无匹配项") } else { tr("正在查找") }, self.tone.dim))]; }
        self.set_groups(v, true)
    }

    // ---------- Providers ----------

    fn set_vendors(&self, set: &Settings, split: bool) -> El {
        let Some(all) = &set.providers else { return self.set_whole(set, self.set_read(set, List::Providers)) };
        let new = matches!(set.sub(), Some(Sub::Vendors | Sub::Vendor(_)));
        let mut list: Vec<El> = all.iter().map(|p| {
            // Only what's wrong is said here.
            let bad = if p.key == "missing" { Some(tr("未设置密钥")) } else if p.reason.is_some() || p.error.is_some() { Some(tr("出错")) } else { None };
            self.set_one(set, format!("one-{}", p.id), &p.name, bad.map(|b| (b, true)), Sub::Provider(p.id.clone()))
        }).collect();
        list.push(self.set_new(tr("添加供应商"), new && split, Press::Vendors));
        let broken = set.came(&Ask::List(List::Providers)).map(|(_, b)| self.set_wrong(b, false));
        if !split { return self.set_whole(set, broken.into_iter().chain(match set.sub() { Some(s) => self.set_sub(set, s), None => list }).collect()); }
        let of = match set.sub() {
            Some(Sub::Provider(p)) => self.set_provider(set, p),
            Some(s) => self.set_sub(set, s),
            None => match set.looked() { Some(p) => self.set_provider(set, &p), None => vec![self.set_note(tr("暂无供应商。添加供应商和密钥后即可开始对话。")), self.set_buttons([self.main(tr("添加供应商"), "set-add", Do::Set(Press::Vendors))])] },
        };
        self.set_both(set, list, broken.into_iter().chain(of).collect())
    }
    /// What's looked at in place of a page, or beside its list.
    fn set_sub(&self, set: &Settings, sub: &Sub) -> Vec<El> {
        let title = match sub {
            Sub::Provider(p) => set.provider(p).map_or(p, |p| &p.name).clone(), Sub::Model(p, m) => set.provider(p).and_then(|p| p.model(m)).map_or(m.clone(), |m| m.name.to_string()),
            Sub::AddModel(_) => tr("添加模型").into(), Sub::Vendors => tr("添加供应商").into(), Sub::Vendor(Some((_, n))) => tr!("添加 {}", n), Sub::Vendor(None) => tr("添加自定义供应商").into(),
            Sub::Preset(p) => set.now(&At::Preset(p.clone())), Sub::AddPreset => tr("新建预设").into(),
        };
        let mut v = vec![self.set_top(title)];
        v.extend(match sub {
            Sub::Provider(p) => self.set_provider(set, p), Sub::Model(p, m) => self.set_model(set, p, m), Sub::AddModel(_) => self.set_add_model(set), Sub::Vendors => self.set_choose(set), Sub::Vendor(of) => self.set_add_vendor(set, of),
            Sub::Preset(p) => self.set_preset(set, p), Sub::AddPreset => self.set_add_preset(set),
        });
        v
    }
    fn set_gone(&self) -> Vec<El> { vec![self.set_note(tr("此项已不存在。"))] }
    fn set_provider(&self, set: &Settings, id: &str) -> Vec<El> {
        let t = &self.tone;
        let Some(p) = set.provider(id) else { return self.set_gone() };
        let at = |o: Of| At::Provider(id.into(), o);
        let line = |o: Of, label: &str, hint: &str| { let at = at(o); self.set_form(set, label, &at, None, self.set_field(set, &at, hint, None, "")) };
        let mut out = vec![];
        if let Some(r) = p.reason.as_ref().or(p.error.as_ref()) { out.push(self.set_wrong(r.as_str(), true)); }
        let key = match p.key.as_str() { "secret" => tr("已保存，留空则不更改"), "env" => tr("来自环境变量，填写后改用新的"), "none" => tr("不使用密钥"), _ if p.shared => tr("使用系统共用配置里的密钥，填写后改用新的"), _ => tr("未设置密钥") };
        out.extend([line(Of::Name, tr("显示名称"), &p.id), line(Of::Url, tr("地址"), tr("未填写时使用模型目录中的地址")), self.set_form(set, tr("接口"), &at(Of::Api), None, self.set_pick(&at(Of::Api))), line(Of::Key, tr("密钥"), key)]);
        if p.shared { out.push(self.set_hint(tr("来自系统共用，修改后保存到 mi 的配置"))); }
        let ask = Ask::Refresh(id.into());
        let mut b = vec![self.set_button(tr("测试连接"), "set-refresh", Press::Refresh(id.into())).hint(tr("获取模型列表，不产生费用")), el::el().grow(1.0)];
        if !p.shared { b.push(self.set_drop(Gone::Provider(id.into()))); }
        out.push(self.set_buttons(b));
        out.extend(self.set_came(set, &ask));
        out.extend(self.set_came(set, &Ask::Remove(Gone::Provider(id.into()))));
        // Its models.
        let find = set.edits.get(&At::Here).map_or("", |e| e.text.trim());
        let v = by_maker(p, find);
        let n = v.iter().filter(|m| matches!(m, Shown::Model(_))).count();
        out.push(row().w_full().pl(IN).pr(4.0).pt(18.0).pb(2.0).gap(8.0).center_y().child(self.small(if n > 0 { format!("{}  {n}", tr_as("模型", "many")) } else { tr_as("模型", "many").into() }, t.faint).grow(1.0)).child(self.button(Sign::Plus, 28.0, self.look.r6 + 2.0, 14.0, "set-more", tr("添加模型"), Do::Set(Press::Open(Sub::AddModel(id.into()))))));
        if p.models.len() > FEW { out.push(row().w_full().px(IN).pb(6.0).child(self.set_field(set, &At::Here, tr("搜索模型"), Some(Sign::Find), "").grow(1.0))); }
        if v.is_empty() { out.push(row().w_full().px(IN).py(6.0).child(self.t(if p.models.is_empty() { tr("暂无模型") } else { tr("无匹配的模型") }, t.dim))); return out; }
        let heads = v.iter().any(|m| matches!(m, Shown::Maker(_)));
        out.push(self.set_long(set, v.len(), |i| match v[i] {
            Shown::Maker(k) => row().w_full().h(self.look.h32).px(IN).pt(8.0).center_y().child(self.small(k, t.faint)),
            Shown::Model(i) => {
                let m = &p.models[i];
                let full = format!("{id}/{}", m.id);
                let marks: Vec<&str> = [(set.chat == full, tr("默认对话")), (set.sight == full, tr("默认多模态")), (m.custom, tr("自定义")), (!m.usable, tr("不可用"))].iter().filter(|m| m.0).map(|m| m.1).collect();
                // Whose it is stands above.
                let name = if heads { maker(&m.id).and_then(|k| m.name.strip_prefix(k)?.strip_prefix('/')).unwrap_or(&m.name) } else { &m.name };
                self.set_way(format!("model-{}", m.id), name, &marks.join(say::SEP), Press::Open(Sub::Model(id.into(), m.id.to_string())))
            }
        }));
        out
    }
    fn set_model(&self, set: &Settings, id: &str, m: &str) -> Vec<El> {
        let Some(m) = set.provider(id).and_then(|p| p.model(m)) else { return self.set_gone() };
        let at = |o: Of| At::Model(id.into(), m.id.to_string(), o);
        let other = |v: &Val| if v.other.is_empty() { tr("未知").into() } else { tr!("{}（{}）", v.other, v.from) };
        let usual = |v: &Val| v.own.then(|| if v.other.is_empty() { String::new() } else { other(v) });
        let line = |o: Of, label: &str, v: &Val, hint: &str| { let of = other(v); let at = at(o); self.set_form(set, label, &at, usual(v), self.set_field(set, &at, if hint.is_empty() { &of } else { hint }, None, "")) };
        let mut out = vec![];
        if m.id != m.name { out.push(row().w_full().px(IN).pb(4.0).child(text(&*m.id, self.look.t4, self.tone.dim).cut(Cut::Middle).grow(1.0))); }
        if !m.efforts.is_empty() { out.push(self.set_form(set, tr("思考强度"), &at(Of::Effort), None, self.set_pick(&at(Of::Effort)))); }
        out.extend([line(Of::Window, tr("上下文窗口"), &m.window, "").hint(tr("单位为 token，可写成 64k")), line(Of::Output, tr("最大输出"), &m.output, "").hint(tr("单位为 token，可写成 64k")), self.set_form(set, tr("输入类型"), &at(Of::Inputs), usual(&m.inputs).map(|_| String::new()), self.set_pick(&at(Of::Inputs)))]);
        if m.heats { out.push(line(Of::Heat, tr("温度"), &m.heat, if m.heat.other.is_empty() { tr("默认") } else { "" }).hint(tr("0 到 2"))); }
        let (a, gone) = (Ask::Test(id.into(), Some(m.id.to_string())), Gone::Model(id.into(), m.id.to_string()));
        let mut b = vec![self.set_button(tr("测试模型"), "set-test", Press::Test(id.into(), Some(m.id.to_string()))), self.small(tr("发送一条消息，产生少量费用"), self.tone.faint).grow(1.0)];
        if m.custom { b.push(self.set_drop(gone.clone())); }
        out.push(self.set_buttons(b));
        out.extend(self.set_came(set, &a));
        out.extend(self.set_came(set, &Ask::Remove(gone)));
        out
    }
    /// A button that adds what's written above it, and what came of that.
    fn set_adds(&self, set: &Settings, label: &str) -> Vec<El> {
        let busy = self.sets_waits(&Ask::Add);
        let mut v = vec![self.set_buttons([self.main(label, "set-add", Do::Set(Press::Add)).h(self.look.h32)].into_iter().chain(busy.then(|| self.spin(16.0))))];
        if !busy { v.extend(self.set_came(set, &Ask::Add)); }
        v
    }
    fn set_new_field(&self, set: &Settings, o: Of, label: &str, hint: &str) -> El { let at = At::New(o); self.set_form(set, label, &at, None, self.set_field(set, &at, hint, None, "")) }
    fn set_new_pick(&self, set: &Settings, o: Of, label: &str) -> El { let at = At::New(o); self.set_form(set, label, &at, None, self.set_pick(&at)) }
    fn set_add_model(&self, set: &Settings) -> Vec<El> {
        let mut v = vec![self.set_new_field(set, Of::Id, tr("模型名称"), tr("供应商未列出的模型，请按其文档填写"))];
        v.extend(self.set_adds(set, tr("添加")));
        v
    }
    /// Where to choose one that's to be added.
    fn set_choose(&self, set: &Settings) -> Vec<El> {
        let custom = self.set_way("vendor-".into(), tr("自定义…"), tr("手动填写地址"), Press::Open(Sub::Vendor(None)));
        let Some(c) = &set.catalog else { let mut v = vec![custom]; v.extend(self.set_read(set, List::Catalog)); return v };
        if let Some((_, e)) = set.came(&Ask::List(List::Catalog)) { return vec![custom, self.set_wrong(e, true), row().px(IN).pt(4.0).child(self.set_button(tr("重试"), "set-again", Press::Again(List::Catalog)))]; }
        let list = |k: &str| c[k].as_array().into_iter().flatten().map(|i| (s(&i["id"]), s(&i["name"]))).collect::<Vec<_>>();
        let first = list("featured");
        let rest: Vec<_> = list("all").into_iter().filter(|a| !first.iter().any(|f| f.0 == a.0)).collect();
        let find = set.edits.get(&At::Here).map_or("", |e| e.text.trim());
        let v: Vec<(&str, &str)> = first.into_iter().chain(rest).filter(|i| find.is_empty() || has(find, &[i.0, i.1])).collect();
        let mut out = vec![row().w_full().px(IN).pb(6.0).child(self.set_field(set, &At::Here, tr("按名称或编号搜索"), Some(Sign::Find), "").grow(1.0)), custom];
        if v.is_empty() { out.push(row().w_full().px(IN).py(6.0).child(self.t(tr("无匹配的供应商"), self.tone.dim))); return out; }
        out.push(self.set_long(set, v.len(), |i| { let (id, name) = v[i]; self.set_way(format!("vendor-{id}"), name, if set.provider(id).is_some() { tr("已添加") } else { "" }, Press::Open(Sub::Vendor(Some((id.into(), name.into()))))) }));
        out
    }
    fn set_add_vendor(&self, set: &Settings, of: &Option<(String, String)>) -> Vec<El> {
        let mut v = vec![];
        if of.is_none() { v.extend([self.set_new_field(set, Of::Url, tr("地址"), tr("例如：https://api.example.com/v1")), self.set_new_pick(set, Of::Api, tr("接口")), self.set_new_field(set, Of::Name, tr("显示名称"), tr("未填写时显示编号")), self.set_new_field(set, Of::Id, tr("编号"), tr("例如：relay"))]); }
        v.push(self.set_new_pick(set, Of::Auth, tr("认证")));
        match set.auth {
            0 => v.push(self.set_new_field(set, Of::Key, tr("密钥"), "")),
            1 => { let env = of.as_ref().and_then(|o| set.catalog.as_ref()?["all"].as_array()?.iter().find(|i| i["id"] == *o.0)?["env"][0].as_str()).unwrap_or(""); v.push(self.set_new_field(set, Of::Env, tr("变量名"), env)); }
            _ => {}
        }
        v.extend(self.set_adds(set, tr("添加")));
        v
    }

    // ---------- Presets ----------

    fn set_presets(&self, set: &Settings, split: bool) -> El {
        let Some(p) = &set.presets else { return self.set_whole(set, self.set_read(set, List::Presets)) };
        let adds = matches!(set.sub(), Some(Sub::AddPreset));
        let mut list: Vec<El> = p["presets"].as_array().into_iter().flatten().map(|i| { let id = s(&i["id"]); self.set_one(set, format!("one-{id}"), s(&i["name"]), (i["default"] == true).then(|| (s(&p["marks"]["default"]), false)), Sub::Preset(id.into())) }).collect();
        list.push(self.set_new(tr("新建预设"), adds && split, Press::Open(Sub::AddPreset)));
        let lost = p["missingDefault"].as_str().map(|m| self.set_wrong(tr!("默认预设 {} 不存在", m), true));
        if !split { return self.set_whole(set, lost.into_iter().chain(match set.sub() { Some(s) => self.set_sub(set, s), None => list }).collect()); }
        let of = match (set.sub(), set.looked()) { (Some(Sub::AddPreset), _) => self.set_sub(set, &Sub::AddPreset), (_, Some(p)) => self.set_preset(set, &p), _ => vec![] };
        self.set_both(set, list, lost.into_iter().chain(of).collect())
    }
    fn set_preset(&self, set: &Settings, id: &str) -> Vec<El> {
        let t = &self.tone;
        let Some(v) = set.trees.get(id) else { return self.set_read(set, List::Tree(id.into())) };
        let groups = v["groups"].as_array().into_iter().flatten();
        let mut out = vec![];
        if v["preset"]["builtin"] == true {
            out.push(self.set_hint(tr("内置预设不可修改，请新建预设。")));
            out.push(el::el().h(10.0));
            for g in groups.filter(|g| g["title"].is_string()) { out.push(row().w_full().h(self.look.h32).px(IN).center_y().child(self.t(s(&g["title"]), t.ink).grow(1.0)).child(self.t(if g["on"] == g["total"] { tr("全部开启").into() } else if g["on"] == 0 { tr("全部关闭").into() } else { format!("{}/{}", g["on"], g["total"]) }, t.dim))); }
            return out;
        }
        let at = At::Preset(id.into());
        out.push(self.set_form(set, s(&v["words"]["nameRow"]), &at, None, self.set_field(set, &at, "", None, "")));
        out.push(self.set_buttons([self.set_button(s(&v["words"]["toggleAll"]), "set-every", Press::Every(id.into())), self.set_button(tr("复制…"), "set-copy", Press::Copy(id.into())), el::el().grow(1.0), self.set_drop(Gone::Preset(id.into()))]));
        for a in [Ask::Every(id.into()), Ask::May(id.into()), Ask::Remove(Gone::Preset(id.into()))] { out.extend(self.set_came(set, &a)); }
        for g in groups {
            let of: Vec<&Value> = v["features"].as_array().into_iter().flatten().filter(|f| f["group"] == g["group"]).collect();
            if of.is_empty() { continue; }
            if let Some(title) = g["title"].as_str() { out.push(self.set_head(format!("{title}  {}/{}", g["on"], g["total"]), false)); }
            let cell = |f: &&Value| { let at = At::Has(id.into(), said(&f["id"])); let on = set.hope(&at).map_or(f["on"] == true, |h| *h == true); self.set_cell(set, &at, s(&f["label"]), f["note"].as_str().map(|n| (n, f["warn"] == true)), on) };
            // Two beside each other, one after the other from left to right.
            for two in of.chunks(2) { out.push(row().w_full().gap(12.0).children(two.iter().map(cell)).children((two.len() < 2).then(|| el::el().grow(1.0)))); }
        }
        out
    }
    fn set_add_preset(&self, set: &Settings) -> Vec<El> {
        let mut v = vec![self.set_new_field(set, Of::Name, tr("名称"), ""), self.set_new_pick(set, Of::Base, tr("开始时"))];
        v.extend(self.set_adds(set, tr("新建")));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn provider(ids: &[&str]) -> Provider {
        let mut s = Settings::new(json!({"models": 2}));
        s.wants.clear();
        s.asked.insert(1, (Ask::List(List::Providers), Instant::now()));
        s.take(1, Ok(json!({"providers": [{"id": "p", "name": "P", "models": ids.iter().map(|i| json!({"id": i, "name": i})).collect::<Vec<_>>()}]})));
        s.providers.unwrap().remove(0)
    }
    #[test]
    fn models_are_below_whoever_made_them() {
        let p = provider(&["a/x", "b/y", "a/z", "own"]);
        assert_eq!(by_maker(&p, ""), [Shown::Model(3), Shown::Maker("a"), Shown::Model(0), Shown::Model(2), Shown::Maker("b"), Shown::Model(1)]);
        // Only one of them needs no heading, and neither do none.
        assert_eq!((by_maker(&p, "a/"), by_maker(&p, "q")), (vec![Shown::Model(0), Shown::Model(2)], vec![]));
        assert_eq!(by_maker(&provider(&["m", "n"]), ""), [Shown::Model(0), Shown::Model(1)]);
    }
}
