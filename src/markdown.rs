use crate::canvas::{Canvas, Rect, text_y_centered};
use crate::font::{FontCache, FontFace};
use crate::theme::{Color, Palette};

#[derive(Clone, Debug)]
pub enum MdBlock {
    Heading { level: u8, text: String },
    Paragraph { text: String },
    Bullet { text: String },
    Numbered { num: String, text: String },
    Quote { text: String },
    Rule,
    CodeBlock { lang: String, code: String, closed: bool },
    Table { headers: Vec<String>, rows: Vec<Vec<String>> },
}

pub fn parse_streaming(src: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_owned();
            let mut code = String::new();
            let mut closed = false;
            i += 1;
            while i < lines.len() {
                if lines[i].trim().starts_with("```") {
                    closed = true;
                    i += 1;
                    break;
                }
                if !code.is_empty() {
                    code.push('\n');
                }
                code.push_str(lines[i]);
                i += 1;
            }
            blocks.push(MdBlock::CodeBlock { lang, code, closed });
            continue;
        }

        if trimmed.len() >= 3
            && (trimmed.chars().all(|c| c == '-' || c == ' ')
                || trimmed.chars().all(|c| c == '*' || c == ' '))
            && trimmed.chars().filter(|&c| c == '-' || c == '*').count() >= 3
        {
            blocks.push(MdBlock::Rule);
            i += 1;
            continue;
        }

        if trimmed.starts_with('#') {
            let level = trimmed.chars().take_while(|&c| c == '#').count().min(4) as u8;
            let text = trimmed[level as usize..].trim().to_owned();
            if !text.is_empty() {
                blocks.push(MdBlock::Heading { level, text });
                i += 1;
                continue;
            }
        }

        if let Some(q) = trimmed.strip_prefix('>') {
            let mut body = q.trim_start().to_owned();
            i += 1;
            while i < lines.len() {
                if let Some(next_q) = lines[i].trim().strip_prefix('>') {
                    body.push('\n');
                    body.push_str(next_q.trim_start());
                    i += 1;
                } else {
                    break;
                }
            }
            blocks.push(MdBlock::Quote { text: body });
            continue;
        }

        // Markdown table
        if trimmed.contains('|')
            && i + 1 < lines.len()
            && is_table_sep(lines[i + 1].trim())
        {
            let headers = split_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() {
                let r = lines[i].trim();
                if r.is_empty() || !r.contains('|') {
                    break;
                }
                rows.push(split_table_row(r));
                i += 1;
            }
            blocks.push(MdBlock::Table { headers, rows });
            continue;
        }

        if let Some(rest) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("• "))
        {
            blocks.push(MdBlock::Bullet { text: rest.to_owned() });
            i += 1;
            continue;
        }

        if let Some((num, rest)) = parse_numbered_list(trimmed) {
            blocks.push(MdBlock::Numbered {
                num: num.to_owned(),
                text: rest.to_owned(),
            });
            i += 1;
            continue;
        }

        // Paragraph
        let mut para = line.to_owned();
        i += 1;
        while i < lines.len() {
            let nt = lines[i].trim();
            if nt.is_empty()
                || nt.starts_with("```")
                || nt.starts_with('#')
                || nt.starts_with('>')
                || nt.starts_with("- ")
                || nt.starts_with("* ")
                || parse_numbered_list(nt).is_some()
            {
                break;
            }
            para.push('\n');
            para.push_str(lines[i]);
            i += 1;
        }
        blocks.push(MdBlock::Paragraph { text: para });
    }

    blocks
}

fn is_table_sep(line: &str) -> bool {
    line.contains('-')
        && line.contains('|')
        && line
            .chars()
            .all(|c| c == '|' || c == '-' || c == ':' || c == ' ')
}

fn split_table_row(line: &str) -> Vec<String> {
    line.trim_matches('|')
        .split('|')
        .map(|s| s.trim().to_owned())
        .collect()
}

fn parse_numbered_list(line: &str) -> Option<(&str, &str)> {
    let dot = line.find(". ")?;
    if dot == 0 || dot > 4 {
        return None;
    }
    let num = &line[..dot];
    if num.chars().all(|c| c.is_ascii_digit()) {
        Some((num, &line[dot + 2..]))
    } else {
        None
    }
}

#[derive(Clone, Debug)]
enum Span<'a> {
    Normal(&'a str),
    Bold(&'a str),
    Code(&'a str),
}

fn parse_spans(line: &str) -> Vec<Span<'_>> {
    let mut out = Vec::new();
    let bytes = line.as_bytes();
    let mut i = 0;
    let mut plain_start = 0;

    while i < bytes.len() {
        if bytes[i] == b'`'
            && let Some(rel) = line[i + 1..].find('`')
        {
            if i > plain_start {
                out.push(Span::Normal(&line[plain_start..i]));
            }
            out.push(Span::Code(&line[i + 1..i + 1 + rel]));
            i = i + 2 + rel;
            plain_start = i;
            continue;
        }
        if i + 1 < bytes.len()
            && bytes[i] == b'*'
            && bytes[i + 1] == b'*'
            && let Some(rel) = line[i + 2..].find("**")
        {
            if i > plain_start {
                out.push(Span::Normal(&line[plain_start..i]));
            }
            out.push(Span::Bold(&line[i + 2..i + 2 + rel]));
            i = i + 4 + rel;
            plain_start = i;
            continue;
        }
        i += 1;
    }
    if plain_start < line.len() {
        out.push(Span::Normal(&line[plain_start..]));
    }
    if out.is_empty() {
        out.push(Span::Normal(line));
    }
    out
}

pub struct CopyButtonHit {
    pub rect: Rect,
    pub code: String,
}

/// Render Markdown into `canvas` at `(x, y)` within width `max_w`.
/// Returns total rendered height and any code copy buttons inside `viewport`.
#[allow(clippy::too_many_arguments)]
pub fn render_markdown(
    canvas: &mut Canvas<'_>,
    fonts: &mut FontCache,
    x: f32,
    y: f32,
    max_w: f32,
    src: &str,
    p: &Palette,
    viewport: Rect,
    pointer: (f32, f32),
) -> (f32, Vec<CopyButtonHit>) {
    let blocks = parse_streaming(src);
    let mut cy = y;
    let mut copy_hits = Vec::new();

    for block in blocks {
        match block {
            MdBlock::Heading { level, text } => {
                let sz = match level {
                    1 => 19.0,
                    2 => 16.5,
                    _ => 15.0,
                };
                let lh = sz * 1.45;
                cy += 6.0;
                let clean = text.replace("**", "");
                let lines = canvas.wrap(fonts, &clean, max_w, sz, FontFace::Sans);
                for ln in lines {
                    if cy + lh >= viewport.y && cy <= viewport.bottom() {
                        canvas.text(fonts, x, cy, &ln, sz, p.text, FontFace::Sans);
                    }
                    cy += lh;
                }
                cy += 4.0;
            }
            MdBlock::Paragraph { text } => {
                let sz = 14.0;
                let lh = 22.0;
                let h = draw_rich_text(canvas, fonts, x, cy, max_w, &text, sz, lh, p.text, p, viewport);
                cy += h + 8.0;
            }
            MdBlock::Bullet { text } => {
                let sz = 14.0;
                let lh = 22.0;
                if cy + lh >= viewport.y && cy <= viewport.bottom() {
                    canvas.circle(x + 7.0, cy + 9.0, 2.3, p.accent);
                }
                let h = draw_rich_text(canvas, fonts, x + 18.0, cy, max_w - 18.0, &text, sz, lh, p.text, p, viewport);
                cy += h + 4.0;
            }
            MdBlock::Numbered { num, text } => {
                let sz = 14.0;
                let lh = 22.0;
                let lbl = format!("{num}.");
                if cy + lh >= viewport.y && cy <= viewport.bottom() {
                    canvas.text(fonts, x, cy, &lbl, sz, p.accent, FontFace::Mono);
                }
                let h = draw_rich_text(canvas, fonts, x + 24.0, cy, max_w - 24.0, &text, sz, lh, p.text, p, viewport);
                cy += h + 4.0;
            }
            MdBlock::Quote { text } => {
                let sz = 13.5;
                let lh = 21.0;
                let lines = canvas.wrap(fonts, &text, max_w - 18.0, sz, FontFace::Sans);
                let h = lines.len() as f32 * lh;
                if cy + h >= viewport.y && cy <= viewport.bottom() {
                    canvas.fill_rounded(Rect::new(x, cy + 2.0, 2.5, (h - 4.0).max(12.0)), 1.2, p.border_focus);
                    let mut ly = cy;
                    for ln in &lines {
                        canvas.text(fonts, x + 14.0, ly, ln, sz, p.text_dim, FontFace::Sans);
                        ly += lh;
                    }
                }
                cy += h + 8.0;
            }
            MdBlock::Rule => {
                if cy + 12.0 >= viewport.y && cy <= viewport.bottom() {
                    canvas.fill_rect(Rect::new(x, cy + 5.0, max_w, 1.0), p.border);
                }
                cy += 12.0;
            }
            MdBlock::CodeBlock { lang, code, closed } => {
                let hdr_h = 28.0;
                let code_sz = 13.0;
                let lh = 19.5;
                let code_lines: Vec<String> = if code.is_empty() {
                    vec![String::new()]
                } else {
                    canvas.wrap(fonts, &code, max_w - 24.0, code_sz, FontFace::Mono)
                };
                let box_h = hdr_h + code_lines.len() as f32 * lh + 14.0;
                let rect = Rect::new(x, cy, max_w, box_h);
                if rect.bottom() >= viewport.y && rect.y <= viewport.bottom() {
                    canvas.fill_rounded(rect, 8.0, p.code_bg);
                    canvas.stroke_rounded(rect, 8.0, 1.0, p.border);
                    let hdr = Rect::new(rect.x, rect.y, rect.w, hdr_h);
                    let lang_lbl = if lang.is_empty() {
                        if closed { "code" } else { "streaming…" }
                    } else {
                        lang.as_str()
                    };
                    canvas.text(fonts, hdr.x + 12.0, text_y_centered(hdr, 11.5), lang_lbl, 11.5, p.text_dim, FontFace::Mono);
                    let cp = Rect::new(hdr.right() - 56.0, hdr.y + 4.0, 46.0, 20.0);
                    let cp_bg = if cp.contains(pointer.0, pointer.1) { p.surface_hover } else { p.surface };
                    canvas.fill_rounded(cp, 6.0, cp_bg);
                    let cw = canvas.measure(fonts, "复制", 11.0, FontFace::Sans);
                    canvas.text(fonts, cp.x + (cp.w - cw) * 0.5, text_y_centered(cp, 11.0), "复制", 11.0, p.text_dim, FontFace::Sans);
                    copy_hits.push(CopyButtonHit {
                        rect: cp.intersect(viewport),
                        code: code.clone(),
                    });

                    canvas.fill_rect(Rect::new(rect.x + 1.0, rect.y + hdr_h, rect.w - 2.0, 1.0), p.border);

                    let mut ly = rect.y + hdr_h + 7.0;
                    for ln in &code_lines {
                        if ly + lh >= viewport.y && ly <= viewport.bottom() {
                            let tint = code_line_color(ln, p);
                            canvas.text(fonts, rect.x + 12.0, ly, ln, code_sz, tint, FontFace::Mono);
                        }
                        ly += lh;
                    }
                }
                cy += box_h + 10.0;
            }
            MdBlock::Table { headers, rows } => {
                let cols = headers.len().max(1);
                let col_w = (max_w / cols as f32).max(60.0);
                let row_h = 28.0;
                let total_h = (rows.len() + 1) as f32 * row_h;
                let rect = Rect::new(x, cy, max_w, total_h);
                if rect.bottom() >= viewport.y && rect.y <= viewport.bottom() {
                    canvas.fill_rounded(rect, 8.0, p.code_bg);
                    canvas.stroke_rounded(rect, 8.0, 1.0, p.border);
                    for (ci, h) in headers.iter().enumerate() {
                        let cell = Rect::new(x + ci as f32 * col_w, cy, col_w, row_h);
                        canvas.text_ellipsis(fonts, cell.x + 10.0, text_y_centered(cell, 12.5), col_w - 16.0, h, 12.5, p.accent, FontFace::Sans);
                    }
                    canvas.fill_rect(Rect::new(x + 1.0, cy + row_h, max_w - 2.0, 1.0), p.border);
                    for (ri, r) in rows.iter().enumerate() {
                        let ry = cy + (ri + 1) as f32 * row_h;
                        for (ci, val) in r.iter().take(cols).enumerate() {
                            let cell = Rect::new(x + ci as f32 * col_w, ry, col_w, row_h);
                            canvas.text_ellipsis(fonts, cell.x + 10.0, text_y_centered(cell, 12.5), col_w - 16.0, val, 12.5, p.text, FontFace::Sans);
                        }
                    }
                }
                cy += total_h + 10.0;
            }
        }
    }

    ((cy - y).max(0.0), copy_hits)
}

#[allow(clippy::too_many_arguments)]
fn draw_rich_text(
    canvas: &mut Canvas<'_>,
    fonts: &mut FontCache,
    x: f32,
    y: f32,
    max_w: f32,
    text: &str,
    size_px: f32,
    line_h: f32,
    color: Color,
    p: &Palette,
    viewport: Rect,
) -> f32 {
    let mut cy = y;
    for raw_line in text.split('\n') {
        let spans = parse_spans(raw_line);
        let mut cx = x;
        for span in spans {
            match span {
                Span::Normal(s) | Span::Bold(s) => {
                    let is_bold = matches!(span, Span::Bold(_));
                    let col = if is_bold { p.text } else { color };
                    for ch in s.chars() {
                        let mut buf = [0u8; 4];
                        let cs = ch.encode_utf8(&mut buf);
                        let adv = canvas.measure(fonts, cs, size_px, FontFace::Sans);
                        if cx + adv > x + max_w && cx > x {
                            cx = x;
                            cy += line_h;
                        }
                        if cy + line_h >= viewport.y && cy <= viewport.bottom() {
                            canvas.text(fonts, cx, cy, cs, size_px, col, FontFace::Sans);
                            if is_bold {
                                canvas.text(fonts, cx + 0.5, cy, cs, size_px, col, FontFace::Sans);
                            }
                        }
                        cx += adv;
                    }
                }
                Span::Code(s) => {
                    let csz = (size_px - 1.0).max(11.0);
                    let w = canvas.measure(fonts, s, csz, FontFace::Mono) + 10.0;
                    if cx + w > x + max_w && cx > x {
                        cx = x;
                        cy += line_h;
                    }
                    if cy + line_h >= viewport.y && cy <= viewport.bottom() {
                        let pill = Rect::new(cx, cy - 1.0, w.min(max_w), line_h - 3.0);
                        canvas.fill_rounded(pill, 4.0, p.code_bg);
                        canvas.text_ellipsis(fonts, pill.x + 5.0, text_y_centered(pill, csz), pill.w - 8.0, s, csz, p.accent, FontFace::Mono);
                    }
                    cx += w + 2.0;
                }
            }
        }
        cy += line_h;
    }
    (cy - y).max(line_h)
}

fn code_line_color(line: &str, p: &Palette) -> Color {
    let t = line.trim_start();
    if t.starts_with("//") || t.starts_with('#') || t.starts_with("--") {
        p.text_faint
    } else if t.starts_with('+') && !t.starts_with("+++") {
        p.success
    } else if t.starts_with('-') && !t.starts_with("---") {
        p.danger
    } else if t.starts_with("fn ")
        || t.starts_with("pub ")
        || t.starts_with("let ")
        || t.starts_with("use ")
        || t.starts_with("def ")
        || t.starts_with("struct ")
        || t.starts_with("impl ")
        || t.starts_with("return ")
    {
        p.accent
    } else {
        p.text
    }
}
