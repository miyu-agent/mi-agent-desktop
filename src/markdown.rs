use crate::font::{FontCache, FontFace};
use crate::render::{Rect, Scene};
use crate::theme::{Color, Palette, oklab_mix};

#[derive(Clone, Debug)]
pub enum MdBlock {
    Heading { level: u8, text: String },
    Paragraph(String),
    Bullet(String),
    Numbered { num: usize, text: String },
    Quote(String),
    Code { lang: String, code: String },
    Rule,
    Table { headers: Vec<String>, rows: Vec<Vec<String>> },
}

pub fn parse(src: &str) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim_start();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block (supports streaming unclosed fences!)
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_owned();
            let mut code_lines = Vec::new();
            i += 1;
            while i < lines.len() {
                if lines[i].trim_start().starts_with("```") {
                    i += 1;
                    break;
                }
                code_lines.push(lines[i]);
                i += 1;
            }
            blocks.push(MdBlock::Code {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // Horizontal rule
        if matches!(trimmed, "---" | "***" | "___") {
            blocks.push(MdBlock::Rule);
            i += 1;
            continue;
        }

        // Headings
        if let Some(h) = trimmed.strip_prefix("### ") {
            blocks.push(MdBlock::Heading { level: 3, text: h.to_owned() });
            i += 1;
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("## ") {
            blocks.push(MdBlock::Heading { level: 2, text: h.to_owned() });
            i += 1;
            continue;
        }
        if let Some(h) = trimmed.strip_prefix("# ") {
            blocks.push(MdBlock::Heading { level: 1, text: h.to_owned() });
            i += 1;
            continue;
        }

        // Blockquote
        if let Some(q) = trimmed.strip_prefix("> ") {
            blocks.push(MdBlock::Quote(q.to_owned()));
            i += 1;
            continue;
        }

        // Table (header | sep | rows...)
        if trimmed.starts_with('|')
            && i + 1 < lines.len()
            && lines[i + 1].trim_start().starts_with('|')
            && lines[i + 1].contains("---")
        {
            let headers = split_table_row(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim_start().starts_with('|') {
                rows.push(split_table_row(lines[i].trim_start()));
                i += 1;
            }
            blocks.push(MdBlock::Table { headers, rows });
            continue;
        }

        // Unordered list
        if let Some(li) = trimmed.strip_prefix("- ").or_else(|| trimmed.strip_prefix("* ")) {
            blocks.push(MdBlock::Bullet(li.to_owned()));
            i += 1;
            continue;
        }

        // Ordered list
        if let Some((num_s, rest)) = trimmed.split_once(". ")
            && !num_s.is_empty()
            && num_s.chars().all(|c| c.is_ascii_digit())
            && let Ok(num) = num_s.parse::<usize>()
        {
            blocks.push(MdBlock::Numbered { num, text: rest.to_owned() });
            i += 1;
            continue;
        }

        // Paragraph (coalesce consecutive plain lines)
        let mut para = vec![raw];
        i += 1;
        while i < lines.len() {
            let t = lines[i].trim_start();
            if t.is_empty()
                || t.starts_with("```")
                || t.starts_with('#')
                || t.starts_with("- ")
                || t.starts_with("* ")
                || t.starts_with("> ")
                || t.starts_with('|')
            {
                break;
            }
            para.push(lines[i]);
            i += 1;
        }
        blocks.push(MdBlock::Paragraph(para.join(" ")));
    }

    blocks
}

fn split_table_row(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(|s| s.trim().to_owned())
        .collect()
}

pub struct CopyButtonHit {
    pub rect: Rect,
    pub code: String,
}

#[allow(clippy::too_many_arguments)]
pub fn render_blocks(
    scene: &mut Scene,
    fonts: &mut FontCache,
    x: f32,
    mut y: f32,
    w: f32,
    src: &str,
    clip: Rect,
    p: &Palette,
    copy_hits: &mut Vec<CopyButtonHit>,
) -> f32 {
    let blocks = parse(src);
    for block in blocks {
        match block {
            MdBlock::Heading { level, text } => {
                let (size, gap_top, gap_bot) = match level {
                    1 => (20.0, 10.0, 8.0),
                    2 => (17.0, 10.0, 6.0),
                    _ => (15.0, 8.0, 5.0),
                };
                y += gap_top;
                let line_h = size * 1.42;
                let clean = strip_inline_md(&text);
                for line in scene.wrap_logical(fonts, &clean, w, size, FontFace::Sans) {
                    if y + line_h >= clip.y && y <= clip.bottom() {
                        scene.text(fonts, x, y, &line, size, p.text, FontFace::Sans);
                    }
                    y += line_h;
                }
                y += gap_bot;
            }
            MdBlock::Paragraph(text) => {
                y = render_inline_wrapped(scene, fonts, x, y, w, &text, 14.0, p.text, clip, p);
                y += 8.0;
            }
            MdBlock::Bullet(text) => {
                if y + 20.0 >= clip.y && y <= clip.bottom() {
                    scene.circle(x + 6.0, y + 9.0, 2.5, p.primary);
                }
                y = render_inline_wrapped(scene, fonts, x + 16.0, y, w - 16.0, &text, 14.0, p.text, clip, p);
                y += 4.0;
            }
            MdBlock::Numbered { num, text } => {
                let prefix = format!("{num}.");
                if y + 20.0 >= clip.y && y <= clip.bottom() {
                    scene.text(fonts, x, y, &prefix, 13.5, p.primary, FontFace::Sans);
                }
                y = render_inline_wrapped(scene, fonts, x + 22.0, y, w - 22.0, &text, 14.0, p.text, clip, p);
                y += 4.0;
            }
            MdBlock::Quote(text) => {
                let start_y = y;
                let inner = render_inline_wrapped(
                    scene,
                    fonts,
                    x + 14.0,
                    y + 4.0,
                    w - 20.0,
                    &text,
                    13.5,
                    p.text_muted,
                    clip,
                    p,
                );
                let h = (inner - start_y) + 4.0;
                if start_y + h >= clip.y && start_y <= clip.bottom() {
                    scene.fill_rounded(Rect::new(x, start_y + 2.0, 3.0, (h - 4.0).max(8.0)), 1.5, p.primary, 0.7);
                }
                y = inner + 8.0;
            }
            MdBlock::Rule => {
                if y + 12.0 >= clip.y && y <= clip.bottom() {
                    scene.fill_rounded(Rect::new(x, y + 6.0, w, 1.0), 0.5, p.card_hover, 1.0);
                }
                y += 14.0;
            }
            MdBlock::Code { lang, code } => {
                let code_lines: Vec<&str> = code.split('\n').collect();
                let header_h = 30.0;
                let line_h = 19.5;
                let body_h = (code_lines.len() as f32).max(1.0) * line_h + 18.0;
                let box_r = Rect::new(x, y, w, header_h + body_h);
                if box_r.bottom() >= clip.y && box_r.y <= clip.bottom() {
                    scene.fill_rounded(box_r, 14.0, p.code_bg, 1.0);
                    // Header bar
                    let hdr = Rect::new(box_r.x, box_r.y, box_r.w, header_h);
                    scene.fill_rounded(hdr, 14.0, oklab_mix(p.code_bg, p.card, 0.55), 1.0);
                    scene.fill_rect(Rect::new(box_r.x, box_r.y + header_h - 8.0, box_r.w, 8.0), oklab_mix(p.code_bg, p.card, 0.55));
                    let lang_lbl = if lang.is_empty() { "code" } else { lang.as_str() };
                    scene.text(fonts, box_r.x + 14.0, box_r.y + 8.0, lang_lbl, 11.5, p.text_muted, FontFace::Mono);

                    // Copy button
                    let copy_r = Rect::new(box_r.right() - 60.0, box_r.y + 4.0, 50.0, 22.0);
                    scene.fill_rounded(copy_r, 7.0, p.button, 1.0);
                    scene.text(fonts, copy_r.x + 12.0, copy_r.y + 4.0, "复制", 11.0, p.text, FontFace::Sans);
                    copy_hits.push(CopyButtonHit {
                        rect: copy_r.intersect(clip),
                        code: code.clone(),
                    });

                    // Code lines with lightweight syntax tinting
                    let mut cy = box_r.y + header_h + 9.0;
                    for cl in &code_lines {
                        if cy + line_h >= clip.y && cy <= clip.bottom() {
                            draw_code_line(scene, fonts, box_r.x + 14.0, cy, box_r.w - 28.0, cl, p);
                        }
                        cy += line_h;
                    }
                }
                y += box_r.h + 10.0;
            }
            MdBlock::Table { headers, rows } => {
                let cols = headers.len().max(1);
                let col_w = (w / cols as f32).max(60.0);
                let row_h = 30.0;
                let total_h = (rows.len() as f32 + 1.0) * row_h;
                let tbl = Rect::new(x, y, w, total_h);
                if tbl.bottom() >= clip.y && tbl.y <= clip.bottom() {
                    scene.fill_rounded(tbl, 12.0, p.card, 1.0);
                    scene.fill_rounded(Rect::new(x, y, w, row_h), 12.0, p.card_hover, 1.0);
                    for (c, h) in headers.iter().enumerate() {
                        scene.text_ellipsis(
                            fonts,
                            x + c as f32 * col_w + 10.0,
                            y + 8.0,
                            col_w - 16.0,
                            &strip_inline_md(h),
                            12.0,
                            p.text,
                            FontFace::Sans,
                        );
                    }
                    for (ri, row) in rows.iter().enumerate() {
                        let ry = y + (ri as f32 + 1.0) * row_h;
                        if ri % 2 == 1 {
                            scene.fill_rect(Rect::new(x + 2.0, ry, w - 4.0, row_h), oklab_mix(p.card, p.panel, 0.35));
                        }
                        for (c, cell) in row.iter().enumerate().take(cols) {
                            scene.text_ellipsis(
                                fonts,
                                x + c as f32 * col_w + 10.0,
                                ry + 8.0,
                                col_w - 16.0,
                                &strip_inline_md(cell),
                                12.0,
                                p.text_muted,
                                FontFace::Sans,
                            );
                        }
                    }
                }
                y += total_h + 10.0;
            }
        }
    }
    y
}

fn draw_code_line(scene: &mut Scene, fonts: &mut FontCache, x: f32, y: f32, max_w: f32, line: &str, p: &Palette) {
    let trimmed = line.trim_start();
    let base_color = if trimmed.starts_with("//") || trimmed.starts_with('#') {
        p.text_muted
    } else if trimmed.starts_with("fn ")
        || trimmed.starts_with("pub ")
        || trimmed.starts_with("struct ")
        || trimmed.starts_with("impl ")
        || trimmed.starts_with("let ")
        || trimmed.starts_with("def ")
        || trimmed.starts_with("return ")
        || trimmed.starts_with("if ")
        || trimmed.starts_with("for ")
    {
        p.primary
    } else if trimmed.contains('"') {
        p.tertiary
    } else {
        p.text
    };
    scene.text_ellipsis(fonts, x, y, max_w, line, 12.5, base_color, FontFace::Mono);
}

#[allow(clippy::too_many_arguments)]
fn render_inline_wrapped(
    scene: &mut Scene,
    fonts: &mut FontCache,
    x: f32,
    mut y: f32,
    w: f32,
    text: &str,
    size: f32,
    base_color: Color,
    clip: Rect,
    p: &Palette,
) -> f32 {
    let line_h = size * 1.50;
    let segments = split_inline_code(text);
    // Flatten words while preserving inline code pill styling
    let mut pen_x = x;
    let max_x = x + w;

    for (is_code, seg) in segments {
        let clean = if is_code { seg } else { strip_emphasis(&seg) };
        let face = if is_code { FontFace::Mono } else { FontFace::Sans };
        let draw_size = if is_code { size * 0.90 } else { size };

        if is_code {
            let sw = scene.measure_logical(fonts, &clean, draw_size, face) + 10.0;
            if pen_x + sw > max_x && pen_x > x {
                pen_x = x;
                y += line_h;
            }
            if y + line_h >= clip.y && y <= clip.bottom() {
                scene.fill_rounded(Rect::new(pen_x, y + 1.0, sw, line_h - 2.0), 5.0, p.card_hover, 0.9);
                scene.text(fonts, pen_x + 5.0, y + 2.0, &clean, draw_size, p.primary, face);
            }
            pen_x += sw + 2.0;
            continue;
        }

        // Character-aware wrapping for smooth CJK + English streaming text
        let mut run = String::new();
        let mut run_w = 0.0;
        for ch in clean.chars() {
            let ch_s = ch.to_string();
            let cw = scene.measure_logical(fonts, &ch_s, draw_size, face);
            if pen_x + run_w + cw > max_x && (pen_x > x || !run.is_empty()) {
                if !run.is_empty() && y + line_h >= clip.y && y <= clip.bottom() {
                    scene.text(fonts, pen_x, y, &run, draw_size, base_color, face);
                }
                run.clear();
                run_w = 0.0;
                pen_x = x;
                y += line_h;
            }
            run.push(ch);
            run_w += cw;
        }
        if !run.is_empty() {
            if y + line_h >= clip.y && y <= clip.bottom() {
                scene.text(fonts, pen_x, y, &run, draw_size, base_color, face);
            }
            pen_x += run_w;
        }
    }
    y + line_h
}

fn split_inline_code(src: &str) -> Vec<(bool, String)> {
    let mut out = Vec::new();
    let mut in_code = false;
    let mut cur = String::new();
    for ch in src.chars() {
        if ch == '`' {
            if !cur.is_empty() {
                out.push((in_code, std::mem::take(&mut cur)));
            }
            in_code = !in_code;
        } else {
            cur.push(ch);
        }
    }
    if !cur.is_empty() {
        out.push((in_code, cur));
    }
    out
}

fn strip_emphasis(s: &str) -> String {
    s.replace("**", "").replace("__", "")
}

pub fn strip_inline_md(s: &str) -> String {
    s.replace("**", "").replace("__", "").replace('`', "")
}
