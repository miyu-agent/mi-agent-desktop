#![forbid(unsafe_code)]

pub mod drawer;
pub mod markdown;
pub mod overlays;
pub mod sidebar;
pub mod theme;
pub mod timeline;

use rune::{Cx, El, col, el, row, text};

use crate::state::{AppState, DrawerTab, ModalKind};
use crate::ui::drawer::{format_tokens, render_drawer};
use crate::ui::overlays::{render_modal, render_toast};
use crate::ui::sidebar::render_sidebar;
use crate::ui::theme::{Palette, palette, typo};
use crate::ui::timeline::render_main_area;

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let p = palette(s.dark);

    let mut body = row().w_full().grow(1.0).shrink();
    if s.sidebar_open {
        body = body.child(render_sidebar(s, p));
    }
    body = body.child(render_main_area(s, p));
    if let Some(tab) = s.drawer {
        body = body.child(render_drawer(s, tab, p));
    }

    let mut root = col()
        .w_full()
        .h_full()
        .fill(p.bg)
        .child(render_header(s, p))
        .child(body);

    if let Some(kind) = s.modal {
        root = root.child(render_modal(s, kind, p));
    }
    if let Some(msg) = &s.toast {
        root = root.child(render_toast(msg, p));
    }
    root
}

fn render_header(s: &AppState, p: Palette) -> El {
    let sidebar_btn = el()
        .key("header-sidebar-toggle")
        .px(8.0)
        .py(5.0)
        .radius(6.0)
        .hover(p.surface_hover)
        .child(text("☰").font(typo::LABEL).color(p.text_muted))
        .on_press(|st: &mut AppState| st.sidebar_open = !st.sidebar_open);

    let title_text = if s.active_session_id.is_some() {
        if s.active_session_title.is_empty() {
            "新会话".to_owned()
        } else {
            s.active_session_title.clone()
        }
    } else {
        "LiteMiyu · 御剑".to_owned()
    };

    let title_el = el()
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .hover(p.surface_hover)
        .child(text(title_text).font(typo::LABEL).color(p.text))
        .on_press(|st: &mut AppState| {
            if st.active_session_id.is_some() {
                st.rename_input = rune::TextEdit::new(&st.active_session_title);
                st.modal = Some(ModalKind::RenameSession);
            }
        });

    let mut header = row()
        .key("header-bar")
        .w_full()
        .h(46.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(p.sidebar)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(sidebar_btn)
        .child(title_el)
        .child(el().grow(1.0));

    // Compact context & cost pill (clicks open Usage Detail drawer)
    if s.active_session_id.is_some() {
        let u = &s.session_usage;
        let meter_label = if u.context_window > 0 {
            let pct = ((u.context_used as f64 / u.context_window as f64) * 100.0).min(100.0);
            match &u.cost {
                Some(cost) => format!(
                    "{} / {} ({:.0}%) · {}",
                    format_tokens(u.context_used),
                    format_tokens(u.context_window),
                    pct,
                    cost
                ),
                None => format!(
                    "{} / {} ({:.0}%)",
                    format_tokens(u.context_used),
                    format_tokens(u.context_window),
                    pct
                ),
            }
        } else if u.total > 0 {
            format!("累计 {}", format_tokens(u.total))
        } else {
            "明细".to_owned()
        };

        header = header.child(
            el()
                .key("header-usage-btn")
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .fill(if s.drawer == Some(DrawerTab::Usage) {
                    p.accent_soft
                } else {
                    p.surface
                })
                .hover(p.surface_hover)
                .border(1.0, p.border)
                .child(
                    text(meter_label)
                        .font(typo::CAPTION.mono())
                        .color(if s.drawer == Some(DrawerTab::Usage) {
                            p.accent_text
                        } else {
                            p.text_muted
                        }),
                )
                .on_press(|st: &mut AppState| st.toggle_drawer(DrawerTab::Usage)),
        );

        let running = s.running_jobs_count();
        let sub_label = if running > 0 {
            format!("● 子代理/任务 ({running})")
        } else {
            "子代理/任务".to_owned()
        };
        header = header.child(
            el()
                .key("header-agents-btn")
                .px(10.0)
                .py(5.0)
                .radius(6.0)
                .fill(
                    if matches!(s.drawer, Some(DrawerTab::Subagents | DrawerTab::Jobs)) {
                        p.accent_soft
                    } else {
                        p.surface
                    },
                )
                .hover(p.surface_hover)
                .border(1.0, p.border)
                .child(
                    text(sub_label)
                        .font(typo::CAPTION)
                        .color(if running > 0 { p.success } else { p.text_muted }),
                )
                .on_press(|st: &mut AppState| st.toggle_drawer(DrawerTab::Subagents)),
        );
    }

    header
        .child(
            el()
                .key("header-palette-btn")
                .px(8.0)
                .py(5.0)
                .radius(6.0)
                .hover(p.surface_hover)
                .child(text("⌘K").font(typo::CAPTION.mono()).color(p.text_dim))
                .on_press(|st: &mut AppState| {
                    st.palette_input = rune::TextEdit::new("");
                    st.modal = Some(ModalKind::CommandPalette);
                }),
        )
        .child(
            el()
                .key("header-theme-btn")
                .px(8.0)
                .py(5.0)
                .radius(6.0)
                .hover(p.surface_hover)
                .child(
                    text(if s.dark { "浅色" } else { "深色" })
                        .font(typo::CAPTION)
                        .color(p.text_muted),
                )
                .on_press(|st: &mut AppState| st.dark = !st.dark),
        )
        .child(
            el()
                .key("header-settings-btn")
                .px(8.0)
                .py(5.0)
                .radius(6.0)
                .hover(p.surface_hover)
                .child(text("设置").font(typo::CAPTION).color(p.text_muted))
                .on_press(|st: &mut AppState| st.open_settings_modal()),
        )
}
