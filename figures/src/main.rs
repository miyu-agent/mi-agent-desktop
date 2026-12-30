//! Draws formulas and diagrams for the window, which starts this once there's something to draw and ends it soon after.
//! Each line that comes in is one of them, and each that goes out says what came of it, in the same order:
//!
//!   {"kind":"math"|"inline"|"mermaid","text":"…","to":"/file.svg","ink":"#rrggbb",…}
//!   {"w":1.0,"h":1.0,"down":0.0}  or  {"error":"…"}
//!
//! Formulas are measured in the size of their letters, and `down` is how much of one is below the line. Diagrams are measured in points.

use std::io::{BufRead, Write};

use merman::{MermaidEngine, OperationControl, RenderOutput, RenderRequest, Renderer, SourcePresentationConfig, SvgRequest};
use ratex_layout::{LayoutOptions, layout, to_display_list};
use ratex_svg::{SvgColorSyntax, SvgOptions, render_to_svg_with_color_syntax};
use ratex_types::{color::Color, math_style::MathStyle};
use serde_json::{Value, json};

/// Units for the size of a letter in the file. Only what's drawn from them matters.
const EM: f64 = 40.0;
/// No formula is larger than so many letters, however it's written.
const LARGEST: f64 = 600.0;
/// Around a formula, as some letters reach out of the place they take up.
const PAD: f64 = 2.0;

fn main() {
    // Whatever is written, this neither eats up the memory nor goes on for ever.
    let most = |what, n: u64| unsafe { libc::setrlimit(what, &libc::rlimit { rlim_cur: n, rlim_max: n }) };
    most(libc::RLIMIT_AS, 1 << 30);
    most(libc::RLIMIT_CPU, 60);
    most(libc::RLIMIT_CORE, 0);
    unsafe { libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) };
    let mut out = std::io::stdout();
    for l in std::io::stdin().lock().lines() {
        let Ok(l) = l else { return };
        let r = serde_json::from_str(&l).map_err(|e| e.to_string()).and_then(|q| draw(&q)).unwrap_or_else(|e| json!({ "error": e.trim() }));
        if writeln!(out, "{r}").and_then(|()| out.flush()).is_err() { return; }
    }
}
fn draw(q: &Value) -> Result<Value, String> {
    let s = |k: &str| q[k].as_str().unwrap_or_default();
    let (svg, r) = match s("kind") {
        "mermaid" => diagram(s("text"), q)?,
        k => formula(s("text"), k == "math", s("ink"))?,
    };
    // It's whole once it's there.
    let new = format!("{}.{}", s("to"), std::process::id());
    std::fs::write(&new, svg).and_then(|()| std::fs::rename(&new, s("to"))).map_err(|e| e.to_string())?;
    Ok(r)
}
/// The parts of a colour like #rrggbb, up to 1.
fn color(s: &str) -> [f32; 3] { let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0); [n >> 16, n >> 8, n].map(|v| (v & 255) as f32 / 255.0) }

fn formula(text: &str, alone: bool, ink: &str) -> Result<(String, Value), String> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let v = ratex_parser::parser::parse(&text).map_err(|e| e.to_string())?;
    let [r, g, b] = color(ink);
    let o = LayoutOptions::default().with_style(if alone { MathStyle::Display } else { MathStyle::Text }).with_color(Color { r, g, b, a: 1.0 });
    let v = to_display_list(&layout(&v, &o));
    let (w, h) = (v.width, v.height + v.depth);
    if !(w.is_finite() && h.is_finite() && w <= LARGEST && h <= LARGEST) { return Err("公式太大".into()); }
    if v.items.is_empty() || w <= 0.0 { return Err("公式里没有内容".into()); }
    let svg = render_to_svg_with_color_syntax(&v, &SvgOptions { font_size: EM, padding: PAD, embed_glyphs: true, ..SvgOptions::default() }, SvgColorSyntax::Rgb);
    let p = PAD / EM;
    Ok((svg, json!({ "w": w + p * 2.0, "h": h + p * 2.0, "down": v.depth + p })))
}

fn diagram(text: &str, q: &Value) -> Result<(String, Value), String> {
    let theme = SourcePresentationConfig::from_value(json!({ "theme": "base", "fontFamily": q["font"], "themeVariables": looks(q), "flowchart": { "curve": "basis" } }));
    let r = Renderer::new().with_presentation_engine(MermaidEngine::new().with_site_config(theme));
    match r.render(RenderRequest::svg(text, OperationControl::new(), SvgRequest::default())).map_err(|e| e.to_string())? {
        RenderOutput::Svg(Some(s)) => { let s = s.svg().to_owned(); let (w, h) = size(&s).ok_or("no size")?; Ok((s, json!({ "w": w, "h": h, "down": 0.0 }))) }
        _ => Err("不认识这种图".into()),
    }
}
/// How large it says it is.
fn size(s: &str) -> Option<(f64, f64)> {
    let head = &s[s.find("<svg")?..];
    let head = &head[..head.find('>')?];
    let v = head.split("viewBox=\"").nth(1)?.split('"').next()?;
    let v: Vec<f64> = v.split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
    (v.len() == 4 && v[2] > 0.0 && v[3] > 0.0).then(|| (v[2], v[3]))
}

/// The colours of the window, by the names that Mermaid has for them.
fn looks(q: &Value) -> Value {
    let c = |k: &str| color(q[k].as_str().unwrap_or("#808080"));
    let (ink, view, accent) = (c("ink"), c("view"), c("accent"));
    let dark = lum(view) < 0.5;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| hex(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t));
    let (box_, border, line) = (mix(view, accent, if dark { 0.2 } else { 0.13 }), mix(view, accent, 0.6), mix(view, ink, 0.55));
    let (soft, faint, note) = (mix(view, ink, 0.05), mix(view, ink, 0.2), mix(view, if dark { [0.95, 0.75, 0.35] } else { [1.0, 0.8, 0.3] }, 0.22));
    let (ink, view) = (hex(ink), hex(view));
    let mut v = json!({ "darkMode": dark, "fontSize": "14px", "pieOpacity": "1" });
    for (names, c) in [
        ("background edgeLabelBackground labelBackgroundColor sequenceNumberColor altSectionBkgColor attributeBackgroundColorOdd rowOdd relationLabelBackground pieStrokeColor quadrant2Fill quadrant4Fill commitLabelBackground", &view),
        ("textColor titleColor primaryTextColor secondaryTextColor tertiaryTextColor nodeTextColor classText labelColor transitionLabelColor stateLabelColor actorTextColor signalTextColor labelTextColor loopTextColor noteTextColor taskTextColor taskTextOutsideColor taskTextLightColor taskTextDarkColor taskTextClickableColor relationLabelColor requirementTextColor", &ink),
        ("pieTitleTextColor pieSectionTextColor pieLegendTextColor quadrant1TextFill quadrant2TextFill quadrant3TextFill quadrant4TextFill quadrantPointTextFill quadrantXAxisTextFill quadrantYAxisTextFill quadrantTitleFill commitLabelColor tagLabelColor", &ink),
        ("lineColor defaultLinkColor arrowheadColor transitionColor specialStateColor signalColor doneTaskBorderColor relationColor", &line),
        ("primaryColor mainBkg stateBkg actorBkg taskBkgColor requirementBackground personBkg tagLabelBackground", &box_),
        ("primaryBorderColor nodeBorder innerEndBackground actorBorder activationBorderColor taskBorderColor activeTaskBkgColor activeTaskBorderColor requirementBorderColor personBorder quadrantPointFill tagLabelBorder", &border),
        ("secondaryColor tertiaryColor clusterBkg compositeBackground compositeTitleBackground altBackground labelBoxBkgColor activationBkgColor sectionBkgColor sectionBkgColor2 excludeBkgColor attributeBackgroundColorEven rowEven quadrant1Fill quadrant3Fill", &soft),
        ("secondaryBorderColor tertiaryBorderColor clusterBorder actorLineColor labelBoxBorderColor noteBorderColor doneTaskBkgColor gridColor pieOuterStrokeColor quadrantInternalBorderStrokeFill quadrantExternalBorderStrokeFill", &faint),
        ("noteBkgColor", &note),
    ] { for k in names.split(' ') { v[k] = json!(c); } }
    // One colour for each branch, slice or section: the accent first, then others that are as strong.
    let first = hue(accent);
    let mut row = vec![];
    for i in 0..12 {
        let h = (first + [0.0, 0.42, 0.12, 0.62, 0.28, 0.78, 0.52, 0.9, 0.35, 0.2, 0.7, 0.05][i]) % 1.0;
        let (weak, strong) = if dark { (hsl(h, 0.34, 0.33), hsl(h, 0.45, 0.52)) } else { (hsl(h, 0.62, 0.86), hsl(h, 0.5, 0.58)) };
        for (k, c) in [(format!("cScale{i}"), &weak), (format!("cScaleLabel{i}"), &ink), (format!("cScalePeer{i}"), &strong), (format!("cScaleInv{i}"), &strong), (format!("pie{}", i + 1), &weak), (format!("fillType{i}"), &weak), (format!("git{i}"), &strong), (format!("gitInv{i}"), &strong), (format!("gitBranchLabel{i}"), &view), (format!("venn{}", i + 1), &strong)] { v[k] = json!(c); }
        row.push(strong);
    }
    v["xyChart"] = json!({ "backgroundColor": view, "titleColor": ink, "xAxisLabelColor": ink, "xAxisTitleColor": ink, "xAxisTickColor": line, "xAxisLineColor": line, "yAxisLabelColor": ink, "yAxisTitleColor": ink, "yAxisTickColor": line, "yAxisLineColor": line, "plotColorPalette": row.join(",") });
    v["radar"] = json!({ "axisColor": line, "graticuleColor": faint });
    v
}
fn lum(c: [f32; 3]) -> f32 { c[0] * 0.21 + c[1] * 0.72 + c[2] * 0.07 }
fn hex(c: [f32; 3]) -> String { let v = c.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8); format!("#{:02x}{:02x}{:02x}", v[0], v[1], v[2]) }
fn hue(c: [f32; 3]) -> f32 {
    let (a, z) = (c.iter().fold(0.0f32, |a, b| a.max(*b)), c.iter().fold(1.0f32, |a, b| a.min(*b)));
    if a - z < 0.01 { return 0.58; }
    let h = if a == c[0] { (c[1] - c[2]) / (a - z) } else if a == c[1] { 2.0 + (c[2] - c[0]) / (a - z) } else { 4.0 + (c[0] - c[1]) / (a - z) };
    (h / 6.0).rem_euclid(1.0)
}
fn hsl(h: f32, s: f32, l: f32) -> String { let a = s * l.min(1.0 - l); hex([0.0, 8.0, 4.0].map(|n: f32| { let k = (n + h * 12.0) % 12.0; l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0) })) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn formulas_are_measured() {
        let (svg, r) = formula("x^2", false, "#ffffff").unwrap();
        assert!(svg.contains("<path") && !svg.contains("<text") && r["w"].as_f64().unwrap() < 2.0 && r["down"].as_f64().unwrap() < 0.2, "{r}");
        let (_, r) = formula(r"\frac{a}{b}", true, "#000000").unwrap();
        assert!(r["down"].as_f64().unwrap() > 0.4 && r["h"].as_f64().unwrap() > 1.5, "{r}");
        for s in [r"\frac{a", r"\rule{100000em}{1em}", "", r"\nosuch{x}"] { assert!(formula(s, true, "#000000").is_err(), "{s}"); }
    }
    #[test]
    fn diagrams_say_how_large_they_are() {
        let q = json!({ "ink": "#eeeeee", "view": "#181b20", "accent": "#7fb6e8", "font": "sans-serif" });
        let (svg, r) = diagram("flowchart LR\n A[一] --> B[二]", &q).unwrap();
        assert!(svg.contains("一") && !svg.contains("foreignObject") && r["w"].as_f64().unwrap() > 50.0);
        for s in ["", "你好", "flowchart LR\n A[一"] { assert!(diagram(s, &q).is_err(), "{s}"); }
        assert_eq!((hex(color("#7fb6e8")), hsl(0.0, 1.0, 0.5)), ("#7fb6e8".into(), "#ff0000".into()));
    }
}
