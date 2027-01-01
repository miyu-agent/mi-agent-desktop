mod acp;
mod agent;
mod app;
mod bend;
#[allow(dead_code)] // Until links are drawn with them.
mod cards;
mod changes;
mod clock;
mod ctx;
mod raw;
mod desk;
mod figs;
mod editor;
mod english;
mod files;
mod flow;
mod git;
mod graph;
mod guide;
mod head;
mod keep;
mod lanes;
mod leaf;
mod logo;
mod look;
mod md;
mod menu;
mod notify;
mod own;
mod page;
mod past;
mod panel;
mod paths;
mod pics;
mod portal;
mod rich;
mod say;
 // Until the window shows it.
mod search;
mod settings;
mod sides;
mod signs;
mod tabs;
mod talk;
mod tree;
mod turns;
mod view;
mod web;
mod webview;
mod words;

use words::tr;

fn main() {
    own::take_vars();
    qingqi::set_name(own::NAME);
    // Only the window takes them over. The helpers of an old one may be asked for at any time.
    let kept = if std::env::args().len() < 2 { own::take_over() } else { vec![] };
    words::set(look::read(&std::fs::read_to_string(keep::settings()).unwrap_or_default()).0.speaks());
    if !kept.is_empty() { app::note(kept.iter().map(own::Kept::said)); }
    let arg = |i: usize| std::env::args().nth(i).unwrap_or_default();
    match arg(1).as_str() {
        "" => {}
        "--pictures" => return qingqi::pictures::serve(false, |_| None),
        "--png" => std::process::exit(!pics::serve_png(&arg(2), &arg(3)) as i32),
        "--choose" => return portal::serve(&arg(2), &arg(3), &arg(4)),
        "--notify" => return notify::serve(),
        "--settings" => return print!("{}", look::reference()),
        "--version" => return println!("mi-agent-desktop {}", env!("CARGO_PKG_VERSION")),
        _ => { println!("{}", tr("mi-agent-desktop              打开窗口\nmi-agent-desktop --settings   输出全部设置和默认值\nmi-agent-desktop --version    输出版本")); std::process::exit(if arg(1) == "--help" { 0 } else { 2 }) }
    }
    if !qingqi::theme::is_known() { qingqi::theme::refresh_interface(); }
    let theme = qingqi::theme::load();
    let family = theme.font.clone();
    let desk = std::rc::Rc::new(std::cell::RefCell::new(None));
    let kept = desk.clone();
    let r = qingqi::window::run(own::NAME, own::SHOWN, None, (1180, 760), (420, 360), &family, move |w| app::App::new(theme, w.waker(), true, kept));
    // The window is gone by now. What's still at work ends by itself, and is kept.
    if let Some(d) = desk.borrow_mut().take() { app::finish(d); }
    if let Err(e) = r { eprintln!("mi-agent-desktop: {e}"); std::process::exit(1); }
}
