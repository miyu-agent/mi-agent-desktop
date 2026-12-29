#![forbid(unsafe_code)]

use rune::{El, ScrollSpec, col, el, row, text, text_input};

use crate::state::AppState;
use crate::ui::theme::{Palette, typo};

pub fn short_dir(cwd: &str) -> &str {
    cwd.trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("~")
}

pub fn render_sidebar(s: &AppState, p: Palette) -> El {
    let new_btn = el()
        .key("sidebar-new")
        .w_full()
        .h(34.0)
        .px(12.0)
        .radius(8.0)
        .fill(p.accent_soft)
        .hover(p.surface_hover)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .h_full()
                .center_y()
                .gap(8.0)
                .child(text("+").font(typo::LABEL).color(p.accent))
                .child(text("新建会话").font(typo::LABEL).color(p.accent_text)),
        )
        .on_press(|st: &mut AppState| st.start_new_session_view());

    let search = text_input(&s.session_filter, typo::CAPTION)
        .key("sidebar-search")
        .label("搜索会话")
        .placeholder("搜索会话或目录…", p.text_dim)
        .color(p.text)
        .w_full()
        .h(30.0)
        .px(10.0)
        .py(6.0)
        .radius(7.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .on_edit(|st: &mut AppState| &mut st.session_filter);

    let filtered = s.filtered_sessions();
    let mut list = col().w_full().gap(4.0);
    if filtered.is_empty() {
        list = list.child(
            col().w_full().py(24.0).center().child(
                text(if s.sessions.is_empty() {
                    "暂无历史会话"
                } else {
                    "没有匹配的会话"
                })
                .font(typo::CAPTION)
                .color(p.text_dim),
            ),
        );
    } else {
        for sess in filtered {
            let is_active = s.active_session_id.as_deref() == Some(sess.session_id.as_str());
            let sid = sess.session_id.clone();
            let cwd = sess.cwd.clone();
            let title = sess.title.clone();
            let del_id = sess.session_id.clone();

            let dot_color = if sess.running { p.success } else { p.text_dim };
            let dot = if sess.running { "●" } else { "○" };

            let mut meta_row = row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    text(short_dir(&sess.cwd))
                        .font(typo::CAPTION)
                        .color(p.text_dim)
                        .grow(1.0),
                );
            if sess.subagents > 0 {
                meta_row = meta_row.child(
                    text(format!("+{} 子代理", sess.subagents))
                        .font(typo::CAPTION)
                        .color(p.accent),
                );
            }
            if !sess.updated_at.is_empty() {
                meta_row = meta_row.child(
                    text(sess.updated_at.clone())
                        .font(typo::CAPTION)
                        .color(p.text_dim),
                );
            }

            let row_item = el()
                .key(format!("sess-{}", sess.session_id))
                .w_full()
                .px(10.0)
                .py(8.0)
                .radius(8.0)
                .fill(if is_active { p.surface } else { p.sidebar })
                .hover(p.surface_hover)
                .border(1.0, if is_active { p.border_strong } else { p.sidebar })
                .child(
                    col()
                        .w_full()
                        .gap(3.0)
                        .child(
                            row()
                                .w_full()
                                .gap(6.0)
                                .center_y()
                                .child(text(dot).font(typo::CAPTION).color(dot_color))
                                .child(
                                    text(sess.title.clone())
                                        .font(typo::LABEL)
                                        .color(if is_active { p.text } else { p.text_muted })
                                        .grow(1.0),
                                )
                                .child(
                                    el()
                                        .px(4.0)
                                        .radius(4.0)
                                        .hover(p.elevated)
                                        .child(text("×").font(typo::CAPTION).color(p.text_dim))
                                        .on_press(move |st: &mut AppState| {
                                            st.delete_session(&del_id);
                                        }),
                                ),
                        )
                        .child(meta_row),
                )
                .on_press(move |st: &mut AppState| {
                    st.open_session(sid.clone(), cwd.clone(), title.clone());
                });

            list = list.child(row_item);
        }
    }

    let status_dot = if s.connected { "●" } else { "○" };
    let status_color = if s.connected { p.success } else { p.danger };
    let footer = row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .center_y()
        .gap(6.0)
        .child(text(status_dot).font(typo::CAPTION).color(status_color))
        .child(
            text(if s.connected {
                s.agent_label.clone()
            } else {
                "ACP 未连接".to_owned()
            })
            .font(typo::CAPTION)
            .color(p.text_muted)
            .grow(1.0),
        )
        .child(
            el()
                .px(6.0)
                .py(2.0)
                .radius(5.0)
                .fill(p.surface)
                .hover(p.surface_hover)
                .child(text("重连").font(typo::CAPTION).color(p.text_muted))
                .on_press(|st: &mut AppState| st.reconnect()),
        );

    col()
        .key("sidebar")
        .w(264.0)
        .h_full()
        .fill(p.sidebar)
        .border_sides([0.0, 1.0, 0.0, 0.0], p.border)
        .child(col().w_full().padding(12.0).gap(8.0).child(new_btn).child(search))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .px(8.0)
                .pb(8.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(list),
        )
        .child(footer)
}
