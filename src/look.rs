//! How everything looks: the numbers of the desktop's design, all of them settings, and the colours, all of them from the theme.

use qingqi::el::Color;
use qingqi::theme::{Rgba, Theme};

use crate::words::{self, Tongue, tr, zh};

/// One setting that's a number: its name in the file, from where to where it goes, what it is without one, and what it's for.
pub struct Key { pub name: &'static str, pub least: f32, pub most: f32, pub usual: f32, pub about: &'static str }
macro_rules! keys { ($($at:ident = $name:literal, $least:literal, $most:literal, $usual:literal, $about:expr;)*) => {
    /// The settings that are numbers.
    #[derive(Clone, Copy, PartialEq, Debug)]
    pub struct Nums { $(pub $at: f32),* }
    pub const KEYS: &[Key] = &[$(Key { name: $name, least: $least, most: $most, usual: $usual, about: $about }),*];
    impl Default for Nums { fn default() -> Self { Nums { $($at: $usual),* } } }
    impl Nums {
        fn of(&mut self, name: &str) -> Option<&mut f32> { match name { $($name => Some(&mut self.$at),)* _ => None } }
        pub fn get(mut self, name: &str) -> Option<f32> { self.of(name).map(|v| *v) }
    }
} }
keys! {
    radius = "radius", 0.0, 32.0, 16.0, zh!("圆角。菜单和对话框直接使用，卡片、输入框和按钮据此计算");
    dense = "density", -8.0, 16.0, 0.0, zh!("疏密，加到菜单、列表、按钮和输入框每一项的高度上");
    text = "text-size", 10.0, 24.0, 14.0, zh!("正文字号。标题和小字据此计算");
    motion = "motion", 0.0, 4.0, 1.0, zh!("动画时长的倍数，0 为关闭动画");
    side = "sidebar-width", 180.0, 420.0, 252.0, zh!("左栏的宽度");
    panel = "panel-width", 240.0, 900.0, 360.0, zh!("右栏的默认宽度。未设置时在较宽的窗口中自动加宽，最多 560；浏览器页默认占一半。拖动右栏边缘后按拖动的比例");
    column = "column-width", 480.0, 1600.0, 800.0, zh!("对话的最大宽度");
    narrow = "narrow-below", 400.0, 1600.0, 800.0, zh!("窗口窄于此值时左栏自动收起，打开时浮在对话上方");
    turns = "turns-at-once", 1.0, 200.0, 12.0, zh!("打开会话和向上滚动时，每次载入的轮数");
    lines = "command-lines", -1.0, 60.0, -1.0, zh!("时间线里每条命令显示前几行，点开可以看全部。-1 为跟随终端界面的 tui.timeline_preview_rows，0 为不显示");
    think = "thinking-lines", -1.0, 60.0, -1.0, zh!("时间线里每段思考显示最后几行，点开可以看全部。-1 为跟随终端界面的 tui.timeline_thought_rows，0 为不显示");
    outs = "output-lines", -1.0, 60.0, -1.0, zh!("时间线里每条命令的输出显示最后几行。-1 为跟随终端界面的 tui.timeline_output_rows，0 为不显示");
    output = "output-height", 80.0, 4000.0, 280.0, zh!("展开步骤后输出的最大高度，超出时可滚动");
    tail = "background-lines", 1.0, 60.0, 12.0, zh!("右栏里点开一条后台命令，显示输出的最后几行");
    thumb = "thumbnail-height", 0.0, 1000.0, 120.0, zh!("时间线中图片未展开时的最大高度，0 为不显示");
    sent = "sent-picture-height", 40.0, 2000.0, 200.0, zh!("已发送图片的最大高度");
    picture = "picture-height", 40.0, 4000.0, 420.0, zh!("回答中和展开后图片的最大高度");
    diagram = "diagram-height", 60.0, 4000.0, 600.0, zh!("回答中 mermaid 图的最大高度，超出时缩小显示");
    composer = "composer-height", 60.0, 1000.0, 220.0, zh!("输入框的最大高度");
    fold = "fold-ms", 0.0, 2000.0, 180.0, zh!("步骤收起和展开的时间，毫秒");
    twice = "double-click-ms", 0.0, 400.0, 160.0, zh!("单击展开的文字后等待多少毫秒再收起，这段时间内再次点击为双击选词");
    frames = "answer-frames", 5.0, 240.0, 60.0, zh!("回答逐步显示时每秒的最大刷新次数");
    escape = "stop-ms", 200.0, 5000.0, 1500.0, zh!("按两次 Esc 中断回答的最长间隔，毫秒");
}

/// Which colours: those of the desktop's theme, or one of the two made here.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Shade { #[default] System, Dark, Light }
impl Shade {
    pub const ALL: [(Shade, &'static str); 3] = [(Shade::System, "system"), (Shade::Dark, "dark"), (Shade::Light, "light")];
    pub fn name(self) -> &'static str { Shade::ALL.iter().find(|s| s.0 == self).unwrap().1 }
}

/// What the user's file says.
#[derive(Clone, PartialEq, Debug)]
pub struct Set { pub nums: Nums, pub shade: Shade, /** An answer that's higher than the window stops at its beginning, unless mi's own settings are to say. */ pub stop: Option<bool>, /** Steps are folded up once the answer begins, just as that. */ pub tuck: Option<bool>, /** Thoughts are shown whole, just as that. */ pub whole: Option<bool>, /** The desktop is told once an answer is there. */ pub notify: bool, /** What mi's terminal does. */ pub own: Own, /** The program behind all this. */ pub agent: String, /** The browser page's. */ pub web: crate::web::How, /** The pages that answers lead to are asked for what they're called. */ pub pages: bool, /** The AI may use that. */ pub lends: bool, /** Which language is spoken, if it isn't the desktop's. */ pub tongue: Option<Tongue> }
impl Default for Set { fn default() -> Self { Set { nums: Nums::default(), shade: Shade::System, stop: None, tuck: None, whole: None, notify: false, own: Own::default(), agent: crate::agent::AUTO.into(), web: crate::web::How { program: "auto".into(), search: "auto".into(), args: String::new() }, pages: true, lends: true, tongue: None } } }

impl Set {
    /// The language of the window by now, and its name in the file.
    pub fn speaks(&self) -> Tongue { self.tongue.unwrap_or_else(words::system) }
    pub fn language(&self) -> &'static str { match self.tongue { None => "system", Some(Tongue::Zh) => "zh", Some(Tongue::En) => "en" } }
    pub fn stops(&self) -> bool { self.stop.unwrap_or(self.own.stop) }
    pub fn tucks(&self) -> bool { self.tuck.unwrap_or(self.own.fold) }
    /// The numbers, with those of mi's terminal where the user has said nothing else.
    pub fn all(&self) -> Nums { let or = |v: f32, o: f32| if v < 0.0 { o } else { v.floor() }; Nums { lines: or(self.nums.lines, self.own.lines), think: or(self.nums.think, self.own.think), outs: or(self.nums.outs, self.own.outs), ..self.nums } }
}
/// What mi's terminal does with its steps. The interface doesn't tell of it, so it's read from where the user has set it.
#[derive(Clone, PartialEq, Debug)]
pub struct Own { pub lines: f32, pub think: f32, pub outs: f32, /** Thoughts are shown whole. */ pub whole: bool, pub fold: bool, pub stop: bool, /** What was typed anywhere can be found again, and not only what was in the same session. */ pub shared: bool, /** What opens links and files, if it isn't the desktop's. */ pub opener: String }
impl Default for Own { fn default() -> Self { Own { lines: 0.0, think: 10.0, outs: 0.0, whole: false, fold: true, stop: true, shared: true, opener: String::new() } } }
impl Own {
    /// From its `config.toml`. Anything it couldn't read itself counts for nothing here either.
    pub fn read(s: &str) -> Own {
        let mut o = Own::default();
        let mut of = String::new();
        for l in s.lines().map(str::trim) {
            if let Some(t) = l.strip_prefix('[') { of = t.split(']').next().unwrap_or_default().trim().to_owned(); continue; }
            let Some((k, v)) = l.split_once('=') else { continue };
            let k = if of.is_empty() { k.trim().to_owned() } else { format!("{of}.{}", k.trim()) };
            let v = v.split('#').next().unwrap_or_default().trim();
            let n = v.parse::<f32>().ok().filter(|n| (0.0..=60.0).contains(n));
            let on = match v { "true" => Some(true), "false" => Some(false), _ => None };
            match k.as_str() {
                "tui.timeline_preview_rows" => o.lines = n.unwrap_or(o.lines), "tui.timeline_thought_rows" => o.think = n.unwrap_or(o.think), "tui.timeline_output_rows" => o.outs = n.unwrap_or(o.outs),
                "tui.timeline_expand_thought" => o.whole = on.unwrap_or(o.whole), "tui.timeline_fold" => o.fold = on.unwrap_or(o.fold), "tui.stop_at_answer_top" => o.stop = on.unwrap_or(o.stop), "tui.history_shared" => o.shared = on.unwrap_or(o.shared), "tui.opener" => o.opener = v.trim_matches(|c| matches!(c, '"' | '\'')).trim().into(),
                _ => {}
            }
        }
        o
    }
}

/// The settings that aren't numbers: the name, what can be written, and what it's for.
const WORDS: [(&str, &str, &str); 12] = [
    ("language", "system", zh!("界面的语言：system 跟随系统，zh 中文，en English")),
    ("colors", "system", zh!("配色：system 使用桌面主题的颜色，dark 深色，light 浅色")),
    ("stop-at-start", "mi", zh!("回答超过一屏时停在它的开头：yes 停下，no 一直跟到最后一行，mi 跟随终端界面的 tui.stop_at_answer_top")),
    ("fold-steps", "mi", zh!("回答开始以后把步骤收成一行：yes 收起，no 一直展开，mi 跟随终端界面的 tui.timeline_fold")),
    ("expand-thoughts", "mi", zh!("时间线里直接显示思考的全文：yes 显示，no 只显示最后几行，mi 跟随终端界面的 tui.timeline_expand_thought")),
    ("notify", "no", zh!("回答完成时发桌面通知，只在窗口没有焦点时发：yes 发送，no 不发")),
    ("agent", "auto", zh!("mi 的程序：auto 依次寻找 mi 和 litemiyu，也可以写程序的名称或者完整的路径")),
    ("browser", "auto", zh!("浏览器页用的 Chrome 或 Chromium：auto 自动寻找，off 不要这一页，也可以写程序的名称或者完整的路径")),
    ("link-titles", "yes", zh!("回答中的链接显示网页的标题、图标和配图：yes 打开网页获取，不带登录信息，也不访问本机和内网的地址；no 仅显示网站名称")),
    ("browser-ai", "yes", zh!("AI 可以操作浏览器页：yes 可以，no 不可以。从新会话开始生效")),
    ("search", "auto", zh!("在浏览器页的地址栏里写的不是网址时，用什么搜索：auto 自动，时区是上海时用必应，其他用谷歌；也可以写网址，%s 是写的内容，例如 https://www.google.com/search?q=%s")),
    ("browser-args", "", zh!("启动浏览器页的 Chrome 时另外加上的参数，用空格隔开")),
];

/// What one of those is without the file.
pub fn usual(name: &str) -> Option<&'static str> { WORDS.iter().find(|w| w.0 == name).map(|w| w.1) }

/// Reads such a file. What's wrong in it is said, and what's right counts all the same.
pub fn read(s: &str) -> (Set, Vec<String>) {
    let (mut set, mut wrong) = (Set::default(), vec![]);
    for (n, l) in s.lines().enumerate().map(|(n, l)| (n + 1, l.trim())).filter(|(_, l)| !l.is_empty() && !l.starts_with('#')) {
        let Some((k, v)) = l.split_once('=').map(|(k, v)| (k.trim(), v.trim())) else { wrong.push(tr!("第 {} 行：应写成“名称 = 值”", n)); continue };
        let on = match v { "yes" => Some(Some(true)), "no" => Some(Some(false)), "mi" | "litemiyu" => Some(None), _ => None };
        match k {
            "language" => match v { "system" => set.tongue = None, "zh" => set.tongue = Some(Tongue::Zh), "en" => set.tongue = Some(Tongue::En), _ => wrong.push(tr!("第 {} 行：{} 应为 system、zh 或 en", n, k)) },
            "colors" => if let Some(s) = Shade::ALL.iter().find(|s| s.1 == v) { set.shade = s.0; } else { wrong.push(tr!("第 {} 行：{} 应为 system、dark 或 light", n, k)); },
            "stop-at-start" => if let Some(b) = on { set.stop = b; } else { wrong.push(tr!("第 {} 行：{} 应为 yes、no 或 mi", n, k)); },
            "fold-steps" => if let Some(b) = on { set.tuck = b; } else { wrong.push(tr!("第 {} 行：{} 应为 yes、no 或 mi", n, k)); },
            "expand-thoughts" => if let Some(b) = on { set.whole = b; } else { wrong.push(tr!("第 {} 行：{} 应为 yes、no 或 mi", n, k)); },
            "link-titles" => if let Some(Some(b)) = on { set.pages = b; } else { wrong.push(tr!("第 {} 行：{} 应为 yes 或 no", n, k)); },
            "browser-ai" => if let Some(Some(b)) = on { set.lends = b; } else { wrong.push(tr!("第 {} 行：{} 应为 yes 或 no", n, k)); },
            "notify" => if let Some(Some(b)) = on { set.notify = b; } else { wrong.push(tr!("第 {} 行：{} 应为 yes 或 no", n, k)); },
            "browser" => set.web.program = v.into(),
            "browser-args" => set.web.args = v.into(),
            "search" => if v == "auto" || v.contains("%s") && (v.starts_with("https://") || v.starts_with("http://")) { set.web.search = v.into(); } else { wrong.push(tr!("第 {} 行：{} 应为包含 %s 的网址", n, k)); },
            "agent" => if v.is_empty() { wrong.push(tr!("第 {} 行：{} 不能为空", n, k)); } else { set.agent = v.into(); },
            _ => match (KEYS.iter().find(|x| x.name == k), v.parse::<f32>()) {
                (None, _) => wrong.push(tr!("第 {} 行：设置项 {} 不存在", n, k)),
                (Some(x), Ok(f)) if (x.least..=x.most).contains(&f) => *set.nums.of(k).unwrap() = f,
                (Some(x), _) => wrong.push(tr!("第 {} 行：{} 应为 {} 到 {}", n, k, x.least, x.most)),
            },
        }
    }
    (set, wrong)
}
/// Such a file with this set in it, or as it is without one. Whatever else is written there stays as it is.
pub fn put(s: &str, name: &str, value: Option<&str>) -> String {
    let is = |l: &str| l.split_once('=').is_some_and(|(k, _)| k.trim() == name);
    let mut v: Vec<String> = s.lines().map(Into::into).collect();
    // The last one is what counts, and one that's only a remark is where it belongs.
    let on = v.iter().rposition(|l| is(l.trim()));
    let Some(value) = value else {
        // Those before it would count otherwise.
        for l in v.iter_mut().filter(|l| is(l.trim())) { l.insert(0, '#'); }
        return if on.is_some() { v.join("\n") + "\n" } else { s.into() };
    };
    let new = format!("{name} = {value}");
    match on.or_else(|| v.iter().rposition(|l| l.trim().strip_prefix('#').is_some_and(is))) { Some(i) => v[i] = new, None => v.push(new) }
    v.join("\n") + "\n"
}
/// The same with the file itself: all of it at once, and where a link to it leads.
pub fn write(p: &std::path::Path, name: &str, value: Option<&str>) -> std::io::Result<()> {
    use std::fs;
    let to = fs::canonicalize(p).unwrap_or(p.into());
    // One that can't be read isn't written over.
    let old = match fs::read_to_string(&to) { Ok(s) => Some(s), Err(e) if e.kind() == std::io::ErrorKind::NotFound => None, Err(e) => return Err(e) };
    if old.is_none() && value.is_none() { return Ok(()); }
    let new = put(old.as_deref().unwrap_or(""), name, value);
    if old.as_ref() == Some(&new) { return Ok(()); }
    if let Some(d) = to.parent() { fs::create_dir_all(d)?; }
    let by = to.with_extension(format!("conf.{}.new", std::process::id()));
    fs::write(&by, new)?;
    if let Ok(m) = fs::metadata(&to) { fs::set_permissions(&by, m.permissions()).ok(); }
    fs::rename(&by, &to).inspect_err(|_| { fs::remove_file(&by).ok(); })
}
/// The file with every setting in it, each as it is without one. `data/settings.conf` is this.
pub fn reference() -> String {
    let mut s = String::from(tr("# mi agent 的设置。复制到 ~/.config/mi-agent-desktop/settings.conf，去掉要改的那一行开头的 #。\n# 窗口再次得到焦点时生效。没写或写错的项使用下面的默认值。长度的单位是逻辑像素。\n"));
    for (k, v, about) in WORDS { s += &format!("\n# {}\n#{k} = {v}\n", tr(about)); }
    for k in KEYS { s += &tr!("\n# {}，{} 到 {}\n#{} = {}\n", tr(k.about), k.least, k.most, k.name, k.usual); }
    s
}

/// What follows from the numbers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub n: Nums,
    /** Corners of what's on top, of cards, of fields and tiles, of what's in a menu or a list, and of what's in those. */ pub r16: f32, pub r14: f32, pub r12: f32, pub r10: f32, pub r6: f32,
    /** Heights of what's in a menu, in the sidebar, of buttons in dialogs, and of tools and fields. */ pub h32: f32, pub h34: f32, pub h36: f32, pub h38: f32,
    /** Sizes of text: page titles, titles, everything, and what's less important. */ pub t1: f32, pub t2: f32, pub t3: f32, pub t4: f32,
}
/// Letters are drawn on as many whole pixels as come closest to their size. At a size in between, each lies on the pixels in another way, and small ones run together. `k` is how many pixels a point has.
pub fn whole(size: f32, k: f32) -> f32 { ((size * k).round().max(1.0) + 0.002) / k }
pub fn look(n: Nums, k: f32) -> Look {
    let t = |by: f32| whole(n.text * by, k);
    let r = |less: f32| (n.radius - less).max(n.radius / 2.0);
    let h = |v: f32| v + n.dense;
    Look { n, r16: n.radius, r14: r(2.0), r12: r(4.0), r10: r(6.0), r6: (n.radius - 10.0).max(n.radius * 0.375), h32: h(32.0), h34: h(34.0), h36: h(36.0), h38: h(38.0), t1: t(1.57), t2: t(1.14), t3: t(1.0), t4: t(0.93) }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Tone {
    pub chrome: Color, pub view: Color, pub ink: Color, pub accent: Color, /** What's written on that. */ pub on: Color, pub menu: Color,
    pub bad: Color, pub warn: Color, pub ok: Color,
    /** Text that's less important, and even less. */ pub dim: Color, pub faint: Color, /** Text in the theme's colour. */ pub link: Color,
    /** Behind buttons and fields, a field in use, under the pointer, and pressed. */ pub soft: Color, pub used: Color, pub over: Color, pub press: Color,
    /** Between things, and around what's on top. */ pub line: Color, pub edge: Color, /** The line of time. */ pub rail: Color,
    /** Behind code. */ pub code: Color, /** What's chosen, and text that's selected. */ pub pick: Color, /** One of several that something is to be done with. */ pub picked: Color, pub select: Color, /** Over what's behind a dialog. */ pub shade: Color,
    /** A side that lies over the rest. */ pub float: Color, /** How far shadows reach, by what they do on a dark ground. */ pub lifts: f32,
}
impl Tone {
    /// How wide a shadow is. On a light ground, a third of it says as much.
    pub fn lift(&self, by: f32) -> f32 { by * self.lifts }
}

pub fn a(c: Color, by: f32) -> Color { [c[0], c[1], c[2], (by * 255.0).round() as u8] }
/// What's seen of one over the other.
pub fn over(a: Color, b: Color) -> Color { mix([a[0], a[1], a[2], 255], [b[0], b[1], b[2], 255], b[3] as f32 / 255.0) }
pub fn mix(a: Color, b: Color, t: f32) -> Color { std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8) }
fn light(c: Color) -> f32 { let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c[0]) + 0.7152 * f(c[1]) + 0.0722 * f(c[2]) }
pub fn contrast(a: Color, b: Color) -> f32 { let (a, b) = (light(a), light(b)); (a.max(b) + 0.05) / (a.min(b) + 0.05) }
/// As much of `ink` as is wanted, but enough to be read on each of these.
fn readable(ink: Color, part: f32, on: &[Color]) -> Color {
    let mut t = part;
    while t < 1.0 && on.iter().any(|b| contrast(mix(*b, ink, t), *b) < 4.55) { t += 0.01; }
    a(ink, t.min(1.0))
}
/// `c`, as far towards `ink` as it takes to be read on each of these.
fn clear(c: Color, ink: Color, on: &[Color]) -> Color {
    let mut t = 0.0;
    while t < 1.0 && on.iter().any(|b| contrast(mix(c, ink, t), *b) < 4.55) { t += 0.02; }
    mix(c, ink, t)
}

pub fn tone(t: &Theme, shade: Shade) -> Tone {
    let c = |v: Rgba| v.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let hex = |v: u32| [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255];
    let (chrome, view, ink, accent, on, menu) = match shade {
        Shade::System => (c(t.chrome), c(t.view), c(t.text), c(t.accent), c(t.accent_text), c(t.menu)),
        Shade::Dark => (hex(0x30353b), hex(0x1e1e1e), hex(0xffffff), hex(0x2b72ce), hex(0xffffff), hex(0x383838)),
        Shade::Light => (hex(0xf3f8fd), hex(0xffffff), hex(0x24262b), hex(0x1c71d8), hex(0xffffff), hex(0xffffff)),
    };
    let dark = light(ink) > light(view);
    let [bad, warn, ok] = (if dark { [0xff9a8f, 0xf0b45c, 0xa5d6a0] } else { [0xad2a34, 0x895008, 0x1d6b35] }).map(hex);
    let code = mix(view, ink, 0.05);
    // The palest things text is on, with what's under the pointer there.
    let on_all = [view, chrome, menu, code, mix(view, ink, 0.1), mix(chrome, ink, 0.1)];
    Tone {
        chrome, view, ink, accent, on, menu, bad: clear(bad, ink, &on_all), warn: clear(warn, ink, &on_all), ok: clear(ok, ink, &on_all),
        dim: readable(ink, 0.86, &on_all), faint: readable(ink, 0.72, &on_all), link: clear(mix(ink, accent, 0.8), ink, &on_all),
        soft: a(ink, 0.08), used: a(ink, 0.11), over: a(ink, 0.10), press: a(ink, 0.15), line: a(ink, 0.09), edge: a(ink, 0.12), rail: mix(view, ink, 0.2),
        code, pick: a(accent, 0.26), picked: a(accent, 0.16), select: a(accent, 0.35), shade: if dark { [0, 0, 0, 0x99] } else { [0x1c, 0x24, 0x2c, 0x59] },
        // It keeps its colour, and as much shows through as through a menu.
        float: { let c = over(view, chrome); [c[0], c[1], c[2], menu[3]] }, lifts: if dark { 1.0 } else { 0.36 },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_file_is_read_and_what_is_wrong_is_said() {
        let (s, w) = read("# x\nradius = 20\ncolors=light\n\ntext-size = 99\nfoo = 1\nbar\nfold-steps = no\nagent = /opt/x y\nstop-at-start = maybe");
        assert_eq!((s.nums.radius, s.shade, s.nums.text, s.tucks(), s.agent.as_str(), s.stops()), (20.0, Shade::Light, 14.0, false, "/opt/x y", true));
        assert_eq!(w.len(), 4, "{w:?}");
        // What a user wrote may be private, and isn't repeated.
        assert!(w.iter().all(|w| !w.contains("99") && !w.contains("maybe")));
    }
    #[test]
    fn one_line_changes_and_the_others_stay() {
        let s = "# mine\nradius = 12\n#density = 0\n\ntext-size=15 \nradius = 20\n";
        assert_eq!(put(s, "radius", Some("16")), "# mine\nradius = 12\n#density = 0\n\ntext-size=15 \nradius = 16\n");
        assert_eq!(put(s, "density", Some("4")), "# mine\nradius = 12\ndensity = 4\n\ntext-size=15 \nradius = 20\n");
        let off = put(s, "radius", None);
        assert_eq!((read(&off).0.nums.radius, read(&off).0.nums.text, read(&off).1), (16.0, 15.0, Vec::<String>::new()));
        assert_eq!((put("", "motion", Some("0")), put("x", "motion", None)), ("motion = 0\n".into(), "x".into()));
        // The file with all of them in it only gets one less remark.
        let all = put(&reference(), "notify", Some("yes"));
        assert!(all.lines().count() == reference().lines().count() && read(&all).0.notify);
    }
    #[test]
    fn a_file_is_written_where_its_link_leads() {
        let d = std::env::temp_dir().join(format!("mi-agent-desktop-look-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a")).unwrap();
        let (file, link) = (d.join("a/mine.conf"), d.join("settings.conf"));
        std::fs::write(&file, "radius = 9\n").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        write(&link, "radius", Some("10")).unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "radius = 10\n");
        std::fs::write(&file, [0xff, 0xfe]).unwrap();
        assert!(write(&link, "radius", Some("11")).is_err());
        write(&d.join("b/new.conf"), "radius", None).unwrap();
        assert!(!d.join("b").exists());
        std::fs::remove_dir_all(&d).ok();
    }
    #[test]
    fn the_terminal_has_its_say() {
        let own = Own::read("tui.timeline_fold = false\n[tui]\nkeys = \"vim\"\n\ntimeline_output_rows = 0\ntimeline_thought_rows = 12 # mine\ntimeline_preview_rows = 99\ntimeline_expand_thought=true\n[other]\ntimeline_thought_rows = 3");
        assert_eq!(own, Own { think: 12.0, whole: true, fold: false, ..Own::default() });
        let s = Set { own, ..read("command-lines = 4").0 };
        assert_eq!((s.all().lines, s.all().think, s.all().outs, s.tucks(), Set { tuck: Some(true), ..s }.tucks()), (4.0, 12.0, 0.0, false, true));
    }
    #[test]
    fn what_was_written_before_still_counts() {
        for v in ["mi", "litemiyu"] { let (s, wrong) = read(&["stop-at-start", "fold-steps", "expand-thoughts"].map(|k| format!("{k} = no\n{k} = {v}\n")).concat()); assert_eq!((s, wrong), (Set::default(), vec![])); }
        assert_eq!(read("fold-steps = me").1, ["第 1 行：fold-steps 应为 yes、no 或 mi"]);
        // Somebody's own choice is taken as it is, and isn't looked for.
        assert_eq!([read("agent = litemiyu").0.agent, read("").0.agent], ["litemiyu", crate::agent::AUTO]);
    }
    #[test]
    fn the_reference_is_up_to_date() {
        let all = reference();
        let on: String = all.lines().map(|l| match l.strip_prefix('#') { Some(l) if !l.starts_with(' ') => l, _ => "" }).collect::<Vec<_>>().join("\n");
        assert_eq!(read(&on), (Set::default(), vec![]));
        assert_eq!(all, include_str!("../data/settings.conf"), "mi-agent-desktop --settings > data/settings.conf");
    }
    #[test]
    fn as_in_the_design() {
        let l = look(Nums::default(), 1.0);
        assert_eq!([l.r16, l.r14, l.r12, l.r10, l.h32, l.h34, l.h36, l.h38], [16.0, 14.0, 12.0, 10.0, 32.0, 34.0, 36.0, 38.0]);
        assert_eq!([l.t1, l.t2, l.t3, l.t4].map(f32::round), [22.0, 16.0, 14.0, 13.0]);
        // Rounder or not, nothing inside is less than half as round.
        assert_eq!(look(Nums { radius: 4.0, ..Nums::default() }, 1.0).r10, 2.0);
    }
    #[test]
    fn all_text_can_be_read() {
        let own = |v: [u32; 6]| { let f = |x: u32| [x >> 16, x >> 8, x, 255].map(|v| (v & 255) as f32 / 255.0); Theme { chrome: f(v[0]), view: f(v[1]), text: f(v[2]), accent: f(v[3]), accent_text: f(v[4]), menu: f(v[5]), border: f(0), selected: f(0), airy: false, icon_theme: String::new(), font: String::new(), font_size: 14.0 } };
        for (t, s) in [(own([0x342626, 0x231919, 0xf0dedd, 0xffb3b1, 0x571d1e, 0x271d1d]), Shade::System), (own([0xf3e2d3, 0xfff8f2, 0x221a14, 0xe0a060, 0xffffff, 0xffffff]), Shade::System), (own([0; 6]), Shade::Dark), (own([0; 6]), Shade::Light)] {
            let c = tone(&t, s);
            for on in [c.view, c.chrome, c.menu, c.code] { for ink in [c.ink, c.dim, c.faint, c.link, c.bad, c.warn, c.ok] {
                let over = mix(on, [ink[0], ink[1], ink[2], 255], ink[3] as f32 / 255.0);
                assert!(contrast(over, on) >= 4.5, "{s:?} {ink:?} on {on:?}: {}", contrast(over, on));
            } }
        }
    }
}
