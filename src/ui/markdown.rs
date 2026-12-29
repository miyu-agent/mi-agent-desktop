#![forbid(unsafe_code)]

use std::cell::RefCell;

use rune::{ClipboardContent, Color, El, Span, Tx, col, el, row, text};
use rune_highlights::{Highlighter, Lang, Token};
use rune_markdown::{CodeBlockKind, Event, Options, Parser, Tag, TagEnd};

use crate::state::AppState;
use crate::ui::theme::{Palette, typo};

thread_local! {
    static HIGHLIGHTER: RefCell<Highlighter> = RefCell::new(Highlighter::new());
}

enum MdBlock {
    Heading { level: u8, text: String },
    Paragraph { text: String, spans: Vec<Span> },
    ListItem { text: String, spans: Vec<Span>, ordered: Option<u64> },
    BlockQuote { text: String },
    CodeBlock { lang: String, code: String },
}

pub fn render_markdown(src: &str, p: Palette) -> El {
    let blocks = parse_blocks(src, p);
    let mut container = col().w_full().gap(8.0);
    for (idx, block) in blocks.into_iter().enumerate() {
        match block {
            MdBlock::Heading { level, text: t } => {
                let style = if level <= 2 {
                    typo::SUBTITLE
                } else {
                    typo::LABEL
                };
                container = container.child(
                    text(t)
                        .font(style)
                        .color(p.text)
                        .w_full()
                        .pt(if idx == 0 { 0.0 } else { 4.0 }),
                );
            }
            MdBlock::Paragraph { text: t, spans } => {
                let mut el_t = text(t).font(typo::BODY).color(p.text).w_full();
                if !spans.is_empty() {
                    el_t = el_t.spans(spans);
                }
                container = container.child(el_t);
            }
            MdBlock::ListItem {
                text: t,
                spans,
                ordered,
            } => {
                let bullet = match ordered {
                    Some(n) => format!("{n}."),
                    None => "•".to_owned(),
                };
                let mut body = text(t).font(typo::BODY).color(p.text).grow(1.0);
                if !spans.is_empty() {
                    body = body.spans(spans);
                }
                container = container.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .pl(4.0)
                        .child(text(bullet).font(typo::BODY).color(p.accent))
                        .child(body),
                );
            }
            MdBlock::BlockQuote { text: t } => {
                container = container.child(
                    row()
                        .w_full()
                        .gap(10.0)
                        .pl(10.0)
                        .py(4.0)
                        .border_sides([0.0, 0.0, 0.0, 2.0], p.accent)
                        .child(text(t).font(typo::BODY).color(p.text_muted).grow(1.0)),
                );
            }
            MdBlock::CodeBlock { lang, code } => {
                container = container.child(render_code_block(&lang, &code, p));
            }
        }
    }
    container
}

fn render_code_block(lang_name: &str, code: &str, p: Palette) -> El {
    let display_lang = if lang_name.is_empty() {
        "text"
    } else {
        lang_name
    };
    let trimmed = code.trim_end_matches('\n');
    let spans = highlight_code(lang_name, trimmed, p);
    let mut code_text = text(trimmed)
        .font(typo::BODY.mono())
        .color(p.text)
        .w_full();
    if !spans.is_empty() {
        code_text = code_text.spans(spans);
    }

    let header = row()
        .w_full()
        .px(12.0)
        .py(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(
            text(display_lang)
                .font(typo::CAPTION.mono())
                .color(p.text_dim)
                .grow(1.0),
        )
        .child(
            el()
                .px(8.0)
                .py(2.0)
                .radius(5.0)
                .fill(p.surface)
                .hover(p.surface_hover)
                .child(text("复制").font(typo::CAPTION).color(p.text_muted))
                .on_press({
                    let copy_src = trimmed.to_owned();
                    move |s: &mut AppState, tx: &mut Tx| {
                        tx.copy_rich(ClipboardContent::new(&copy_src));
                        s.toast = Some("已复制代码块".to_owned());
                    }
                }),
        );

    col()
        .w_full()
        .radius(8.0)
        .fill(p.code_bg)
        .border(1.0, p.border)
        .child(header)
        .child(col().w_full().padding(12.0).child(code_text))
}

fn highlight_code(lang_name: &str, code: &str, p: Palette) -> Vec<Span> {
    if code.is_empty() || code.len() > 64 * 1024 {
        return Vec::new();
    }
    let lang = Lang::from_name(lang_name).unwrap_or_else(|| Lang::from_name_or_auto(lang_name));
    HIGHLIGHTER.with(|cell| {
        let mut hl = cell.borrow_mut();
        let tokens = hl.highlight(lang, code);
        tokens
            .into_iter()
            .filter_map(|(range, tok)| {
                let color = token_color(tok, p)?;
                Some(Span::new(range.start, range.end).color(color))
            })
            .collect()
    })
}

fn token_color(tok: Token, p: Palette) -> Option<Color> {
    let name = tok.name();
    if name.contains("comment") {
        Some(p.syn_comment)
    } else if name.contains("keyword") || name.contains("operator") {
        Some(p.syn_keyword)
    } else if name.contains("string") || name.contains("char") {
        Some(p.syn_string)
    } else if name.contains("number") || name.contains("constant") || name.contains("boolean") {
        Some(p.syn_number)
    } else if name.contains("type") || name.contains("struct") || name.contains("enum") {
        Some(p.syn_type)
    } else if name.contains("function") || name.contains("method") || name.contains("macro") {
        Some(p.syn_func)
    } else {
        None
    }
}

fn parse_blocks(src: &str, p: Palette) -> Vec<MdBlock> {
    let mut blocks = Vec::new();
    let parser = Parser::new_ext(src, Options::all());

    let mut cur_text = String::new();
    let mut cur_spans: Vec<Span> = Vec::new();
    let mut in_heading: Option<u8> = None;
    let mut in_code: Option<String> = None;
    let mut in_quote = false;
    let mut in_list_item = false;
    let mut ordered_counter: Option<u64> = None;
    let mut bold_start: Option<usize> = None;
    let mut italic_start: Option<usize> = None;

    for ev in parser {
        match ev {
            Event::Start(Tag::Heading { level, .. }) => {
                cur_text.clear();
                cur_spans.clear();
                in_heading = Some(level as u8);
            }
            Event::End(TagEnd::Heading(_)) => {
                if let Some(level) = in_heading.take()
                    && !cur_text.is_empty() {
                        blocks.push(MdBlock::Heading {
                            level,
                            text: std::mem::take(&mut cur_text),
                        });
                    }
                cur_spans.clear();
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                cur_text.clear();
                let lang = match kind {
                    CodeBlockKind::Fenced(info) => {
                        info.split_whitespace().next().unwrap_or("").to_owned()
                    }
                    CodeBlockKind::Indented => String::new(),
                };
                in_code = Some(lang);
            }
            Event::End(TagEnd::CodeBlock) => {
                if let Some(lang) = in_code.take() {
                    blocks.push(MdBlock::CodeBlock {
                        lang,
                        code: std::mem::take(&mut cur_text),
                    });
                }
            }
            Event::Start(Tag::BlockQuote(_)) => {
                in_quote = true;
                cur_text.clear();
            }
            Event::End(TagEnd::BlockQuote(_)) => {
                in_quote = false;
                if !cur_text.trim().is_empty() {
                    blocks.push(MdBlock::BlockQuote {
                        text: std::mem::take(&mut cur_text),
                    });
                }
            }
            Event::Start(Tag::List(first)) => {
                ordered_counter = first;
            }
            Event::End(TagEnd::List(_)) => {
                ordered_counter = None;
            }
            Event::Start(Tag::Item) => {
                in_list_item = true;
                cur_text.clear();
                cur_spans.clear();
            }
            Event::End(TagEnd::Item) => {
                in_list_item = false;
                if !cur_text.is_empty() {
                    let ord = ordered_counter.inspect(|&n| {
                        ordered_counter = Some(n + 1);
                    });
                    blocks.push(MdBlock::ListItem {
                        text: std::mem::take(&mut cur_text),
                        spans: std::mem::take(&mut cur_spans),
                        ordered: ord,
                    });
                }
            }
            Event::Start(Tag::Paragraph) => {
                if !in_list_item && !in_quote {
                    cur_text.clear();
                    cur_spans.clear();
                }
            }
            Event::End(TagEnd::Paragraph) => {
                if !in_list_item && !in_quote && !cur_text.is_empty() {
                    blocks.push(MdBlock::Paragraph {
                        text: std::mem::take(&mut cur_text),
                        spans: std::mem::take(&mut cur_spans),
                    });
                }
            }
            Event::Start(Tag::Strong) => {
                bold_start = Some(cur_text.len());
            }
            Event::End(TagEnd::Strong) => {
                if let Some(start) = bold_start.take()
                    && cur_text.len() > start {
                        cur_spans.push(Span::new(start, cur_text.len()).weight(600.0));
                    }
            }
            Event::Start(Tag::Emphasis) => {
                italic_start = Some(cur_text.len());
            }
            Event::End(TagEnd::Emphasis) => {
                if let Some(start) = italic_start.take()
                    && cur_text.len() > start {
                        let mut sp = Span::new(start, cur_text.len());
                        sp.italic = true;
                        cur_spans.push(sp);
                    }
            }
            Event::Code(c) => {
                let start = cur_text.len();
                cur_text.push_str(&c);
                let mut sp = Span::new(start, cur_text.len()).color(p.accent_text);
                sp.mono = true;
                sp.bg = Some(p.surface);
                sp.bg_pad = 3.0;
                cur_spans.push(sp);
            }
            Event::Text(t) => {
                cur_text.push_str(&t);
            }
            Event::SoftBreak | Event::HardBreak => {
                cur_text.push('\n');
            }
            _ => {}
        }
    }

    if !cur_text.trim().is_empty() {
        blocks.push(MdBlock::Paragraph {
            text: cur_text,
            spans: cur_spans,
        });
    }
    blocks
}
