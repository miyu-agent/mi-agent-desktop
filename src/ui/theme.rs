#![forbid(unsafe_code)]

use rune::{Color, hex};

pub mod typo {
    use rune::TextStyle;
    pub const HERO: TextStyle = TextStyle::new(20.0, 600.0);
    pub const SUBTITLE: TextStyle = TextStyle::new(14.0, 600.0);
    pub const BODY: TextStyle = TextStyle::new(13.5, 400.0);
    pub const LABEL: TextStyle = TextStyle::new(12.5, 500.0);
    pub const CAPTION: TextStyle = TextStyle::new(11.5, 400.0);
}

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Color,
    pub sidebar: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub elevated: Color,
    pub code_bg: Color,
    pub border: Color,
    pub border_strong: Color,
    pub text: Color,
    pub text_muted: Color,
    pub text_dim: Color,
    pub accent: Color,
    pub accent_soft: Color,
    pub accent_text: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub user_bubble: Color,
    pub syn_keyword: Color,
    pub syn_string: Color,
    pub syn_comment: Color,
    pub syn_type: Color,
    pub syn_func: Color,
    pub syn_number: Color,
}

fn c(code: &str) -> Color {
    hex(code).unwrap_or_default()
}

pub fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            bg: c("#1c1d20"),
            sidebar: c("#16171a"),
            surface: c("#232529"),
            surface_hover: c("#2b2e34"),
            elevated: c("#2a2d33"),
            code_bg: c("#141518"),
            border: c("#2f3239"),
            border_strong: c("#434854"),
            text: c("#e8ebf2"),
            text_muted: c("#9ca3b5"),
            text_dim: c("#6c7385"),
            accent: c("#8ea6e6"),
            accent_soft: c("#26304a"),
            accent_text: c("#b9cbff"),
            success: c("#6ec89b"),
            warning: c("#e2b96f"),
            danger: c("#e27c7c"),
            user_bubble: c("#252a36"),
            syn_keyword: c("#c099ff"),
            syn_string: c("#9ece6a"),
            syn_comment: c("#6c7385"),
            syn_type: c("#7dcfff"),
            syn_func: c("#8ea6e6"),
            syn_number: c("#ff9e64"),
        }
    } else {
        Palette {
            bg: c("#f7f8fa"),
            sidebar: c("#eff1f5"),
            surface: c("#ffffff"),
            surface_hover: c("#e9ecf2"),
            elevated: c("#ffffff"),
            code_bg: c("#f0f2f6"),
            border: c("#dde1ea"),
            border_strong: c("#bcc4d6"),
            text: c("#1c202a"),
            text_muted: c("#555e73"),
            text_dim: c("#8690a6"),
            accent: c("#4b68bd"),
            accent_soft: c("#e4ebfa"),
            accent_text: c("#2c4796"),
            success: c("#278557"),
            warning: c("#a8741a"),
            danger: c("#c04242"),
            user_bubble: c("#e8eefb"),
            syn_keyword: c("#7c3aed"),
            syn_string: c("#1f7a3e"),
            syn_comment: c("#8690a6"),
            syn_type: c("#0e7490"),
            syn_func: c("#3b5bdb"),
            syn_number: c("#c2410c"),
        }
    }
}
