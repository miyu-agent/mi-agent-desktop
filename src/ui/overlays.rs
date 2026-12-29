#![forbid(unsafe_code)]

use rune::{El, ScrollSpec, col, el, oklcha, row, text, text_input};

use crate::state::{AppState, DrawerTab, ModalKind};
use crate::ui::theme::{Palette, typo};

pub fn render_modal(s: &AppState, kind: ModalKind, p: Palette) -> El {
    let card = match kind {
        ModalKind::Settings => render_settings_card(s, p),
        ModalKind::CommandPalette => render_palette_card(s, p),
        ModalKind::RenameSession => render_rename_card(s, p),
    };

    el()
        .key("modal-backdrop")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(oklcha(0.0, 0.0, 0.0, 0.55))
        .center()
        .child(card)
}

fn render_settings_card(s: &AppState, p: Palette) -> El {
    let header = row()
        .w_full()
        .px(18.0)
        .py(14.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .center_y()
        .child(text("LiteMiyu 设置与系统提示词").font(typo::SUBTITLE).color(p.text).grow(1.0))
        .child(
            el()
                .px(8.0)
                .py(4.0)
                .radius(6.0)
                .hover(p.surface_hover)
                .child(text("关闭").font(typo::CAPTION).color(p.text_muted))
                .on_press(|st: &mut AppState| st.modal = None),
        );

    let mut body = col().w_full().gap(12.0);
    if s.settings.is_empty() {
        body = body.child(
            text("正在从 litemiyu acp 读取配置项，或当前未连接后端。")
                .font(typo::CAPTION)
                .color(p.text_muted),
        );
    } else {
        for item in &s.settings {
            let mut item_col = col()
                .w_full()
                .padding(12.0)
                .gap(6.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .child(
                    row()
                        .w_full()
                        .child(text(item.label.clone()).font(typo::LABEL).color(p.text).grow(1.0))
                        .child(
                            text(item.group_label.clone())
                                .font(typo::CAPTION)
                                .color(p.text_dim),
                        ),
                );
            if !item.help.is_empty() {
                item_col = item_col.child(
                    text(item.help.clone())
                        .font(typo::CAPTION)
                        .color(p.text_muted)
                        .w_full(),
                );
            }
            if !item.choices.is_empty() {
                let mut choices_row = row().w_full().gap(6.0);
                for ch in &item.choices {
                    let selected = item.value == ch.value;
                    let key = item.key.clone();
                    let val = ch.value.clone();
                    choices_row = choices_row.child(
                        el()
                            .px(10.0)
                            .py(5.0)
                            .radius(6.0)
                            .fill(if selected { p.accent_soft } else { p.code_bg })
                            .border(1.0, if selected { p.accent } else { p.border })
                            .child(
                                text(ch.label.clone())
                                    .font(typo::CAPTION)
                                    .color(if selected { p.accent_text } else { p.text_muted }),
                            )
                            .on_press(move |st: &mut AppState| {
                                st.save_setting_choice(&key, &val);
                            }),
                    );
                }
                item_col = item_col.child(choices_row);
            } else {
                item_col = item_col.child(
                    text(format!(
                        "当前值：{}",
                        if item.value.is_empty() {
                            "（默认）"
                        } else {
                            &item.value
                        }
                    ))
                    .font(typo::CAPTION.mono())
                    .color(p.accent_text),
                );
            }
            body = body.child(item_col);
        }
    }

    let prompt_section = col()
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(8.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .center_y()
                .child(text("自定义系统提示词").font(typo::LABEL).color(p.text).grow(1.0))
                .child(
                    el()
                        .px(10.0)
                        .py(4.0)
                        .radius(6.0)
                        .fill(p.accent_soft)
                        .child(text("保存提示词").font(typo::CAPTION).color(p.accent_text))
                        .on_press(|st: &mut AppState| st.save_system_prompt()),
                ),
        )
        .child(
            text_input(&s.system_prompt, typo::BODY)
                .key("settings-system-prompt")
                .label("自定义系统提示词")
                .placeholder("输入全局系统提示词…", p.text_dim)
                .color(p.text)
                .w_full()
                .h(96.0)
                .padding(10.0)
                .radius(6.0)
                .fill(p.code_bg)
                .border(1.0, p.border)
                .on_edit(|st: &mut AppState| &mut st.system_prompt),
        );

    body = body.child(prompt_section);

    col()
        .w(640.0)
        .h(560.0)
        .radius(12.0)
        .fill(p.bg)
        .border(1.0, p.border_strong)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .padding(16.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body),
        )
}

type PaletteEntry = (&'static str, &'static str, fn(&mut AppState));

fn render_palette_card(s: &AppState, p: Palette) -> El {
    let q = s.palette_input.text.trim().to_lowercase();
    let commands: Vec<PaletteEntry> = vec![
        ("新建会话", "Ctrl+N", |st| {
            st.start_new_session_view();
            st.modal = None;
        }),
        ("切换侧边会话栏", "Ctrl+B", |st| {
            st.sidebar_open = !st.sidebar_open;
            st.modal = None;
        }),
        ("切换深色 / 浅色主题", "", |st| {
            st.dark = !st.dark;
            st.modal = None;
        }),
        ("打开会话用量明细", "", |st| {
            st.toggle_drawer(DrawerTab::Usage);
            st.modal = None;
        }),
        ("打开子代理面板", "", |st| {
            st.toggle_drawer(DrawerTab::Subagents);
            st.modal = None;
        }),
        ("压缩当前上下文 (/compact)", "", |st| {
            st.trigger_compact();
            st.modal = None;
        }),
        ("撤销上一轮", "", |st| {
            st.trigger_undo();
            st.modal = None;
        }),
        ("打开设置与系统提示词", "", |st| {
            st.open_settings_modal();
        }),
        ("重新连接 litemiyu acp", "", |st| {
            st.reconnect();
            st.modal = None;
        }),
    ];

    let mut list = col().w_full().gap(4.0);
    for (name, shortcut, action) in commands {
        if !q.is_empty() && !name.to_lowercase().contains(&q) {
            continue;
        }
        list = list.child(
            el()
                .w_full()
                .px(12.0)
                .py(9.0)
                .radius(7.0)
                .fill(p.surface)
                .hover(p.surface_hover)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(text(name).font(typo::BODY).color(p.text).grow(1.0))
                        .child(
                            text(shortcut)
                                .font(typo::CAPTION.mono())
                                .color(p.text_dim),
                        ),
                )
                .on_press(action),
        );
    }

    col()
        .w(480.0)
        .padding(14.0)
        .gap(10.0)
        .radius(12.0)
        .fill(p.bg)
        .border(1.0, p.border_strong)
        .child(
            text_input(&s.palette_input, typo::BODY)
                .key("palette-input")
                .label("命令面板搜索")
                .placeholder("输入命令名称… (Esc 关闭)", p.text_dim)
                .color(p.text)
                .w_full()
                .h(38.0)
                .px(12.0)
                .py(8.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .on_edit(|st: &mut AppState| &mut st.palette_input),
        )
        .child(list)
}

fn render_rename_card(s: &AppState, p: Palette) -> El {
    col()
        .w(420.0)
        .padding(16.0)
        .gap(12.0)
        .radius(12.0)
        .fill(p.bg)
        .border(1.0, p.border_strong)
        .child(text("重命名会话").font(typo::SUBTITLE).color(p.text))
        .child(
            text_input(&s.rename_input, typo::BODY)
                .key("rename-input")
                .label("重命名会话")
                .placeholder("输入新的会话标题…", p.text_dim)
                .color(p.text)
                .w_full()
                .h(38.0)
                .px(12.0)
                .py(8.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .on_edit(|st: &mut AppState| &mut st.rename_input),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(
                    el()
                        .px(12.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(p.surface)
                        .hover(p.surface_hover)
                        .child(text("取消").font(typo::CAPTION).color(p.text_muted))
                        .on_press(|st: &mut AppState| st.modal = None),
                )
                .child(
                    el()
                        .px(14.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(p.accent_soft)
                        .child(text("确定").font(typo::CAPTION).color(p.accent_text))
                        .on_press(|st: &mut AppState| {
                            let title = st.rename_input.text.trim().to_owned();
                            if !title.is_empty() {
                                if let (Some(c), Some(sid)) =
                                    (&st.client, &st.active_session_id)
                                {
                                    c.rename_session(sid, &title);
                                }
                                st.active_session_title = title;
                            }
                            st.modal = None;
                        }),
                ),
        )
}

pub fn render_toast(msg: &str, p: Palette) -> El {
    el()
        .key("toast")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(
            col()
                .w_full()
                .h_full()
                .padding(16.0)
                .child(el().grow(1.0))
                .child(
                    row()
                        .w_full()
                        .child(el().grow(1.0))
                        .child(
                            row()
                                .px(14.0)
                                .py(8.0)
                                .gap(10.0)
                                .radius(8.0)
                                .fill(p.elevated)
                                .border(1.0, p.border_strong)
                                .center_y()
                                .child(text(msg).font(typo::CAPTION).color(p.text))
                                .child(
                                    el()
                                        .px(4.0)
                                        .child(text("×").font(typo::CAPTION).color(p.text_dim))
                                        .on_press(|st: &mut AppState| st.toast = None),
                                ),
                        ),
                ),
        )
}
