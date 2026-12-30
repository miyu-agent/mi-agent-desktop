//! Has the desktop let somebody choose files or a folder. Which window that is in is up to the portal.

use std::io::Write;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::process::{Command, Stdio};

use qingqi::bus::{Bus, Msg, Took};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pick { Dir, Files, Pictures, /** Where something is to be saved. */ Save }
impl Pick { const ALL: [(Pick, &'static str, &'static str); 4] = [(Pick::Dir, "dir", "选择目录"), (Pick::Files, "files", "添加文件"), (Pick::Pictures, "pictures", "添加图片"), (Pick::Save, "save", "另存为")]; }

const DESK: [&std::ffi::CStr; 3] = [c"org.freedesktop.portal.Desktop", c"/org/freedesktop/portal/desktop", c"org.freedesktop.portal.FileChooser"];

/// Where the answer comes to, who may give it, and what it is.
struct Asked { at: String, who: String, answer: Option<Vec<String>> }

/// What was chosen, or nothing if nobody wants anything after all. An error if there's no portal that could ask. `parent` is the window it belongs to, and `name` what's to be saved is called.
///
/// A process of its own asks: it waits for as long as the user takes, and the libraries for it are gone with it.
pub fn choose(what: Pick, parent: &str, name: &str) -> Result<Vec<PathBuf>, String> {
    let mut c = Command::new("/proc/self/exe");
    qingqi::process::die_with_us(&mut c);
    let how = Pick::ALL.iter().find(|p| p.0 == what).unwrap().1;
    let o = c.args(["--choose", how, parent, name]).stdin(Stdio::null()).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?;
    if !o.status.success() { return Err(String::from_utf8_lossy(&o.stderr).trim().into()); }
    Ok(o.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| std::ffi::OsString::from_vec(p.to_vec()).into()).collect())
}
/// That process: what was chosen is written to its output, each ended by a zero.
pub fn serve(what: &str, parent: &str, name: &str) {
    let Some(p) = Pick::ALL.iter().find(|p| p.1 == what) else { std::process::exit(2) };
    match asked(p.0, p.2, parent, name) {
        Ok(v) => { let mut o = std::io::stdout().lock(); for p in v { o.write_all(p.as_os_str().as_bytes()).ok(); o.write_all(&[0]).ok(); } }
        Err(e) => { eprintln!("{e}"); std::process::exit(1); }
    }
}
fn asked(what: Pick, title: &str, parent: &str, name: &str) -> Result<Vec<PathBuf>, String> {
    let mut bus = Bus::new(c"/", Asked { at: String::new(), who: String::new(), answer: None }, took)?;
    let r = ask(&mut bus, what, title, parent, name);
    bus.close();
    r.map(|v| v.iter().filter_map(|u| qingqi::from_uri(u)).collect())
}
fn took(s: &mut Asked, m: Msg) -> Took {
    // The portal has gone, and nobody will answer any more.
    if m.interface() == "org.freedesktop.DBus" && m.sender() == "org.freedesktop.DBus" { s.answer.get_or_insert(vec![]); return Took::Yes; }
    // Anybody on the bus can send us one.
    if m.member() != "Response" || m.path() != s.at || m.sender() != s.who { return Took::No; }
    let (chosen, mut uris) = (m.number() == Some(0), vec![]);
    m.options(|k, of| { if k != "uris" || of != "as" { return Some(false); } uris = m.list(c"s", || m.text())?; Some(true) });
    s.answer = Some(if chosen { uris } else { vec![] });
    Took::Yes
}
fn ask(bus: &mut Bus<Asked>, what: Pick, title: &str, parent: &str, name: &str) -> Result<Vec<String>, String> {
    // It's listened for before anything is asked, so that no answer is too quick.
    let token = "litemiyu_desktop";
    let at = format!("/org/freedesktop/portal/desktop/request/{}/{token}", bus.name().trim_start_matches(':').replace('.', "_"));
    let _answer = bus.hear(&format!("type='signal',interface='org.freedesktop.portal.Request',member='Response',path='{at}'")).ok_or("D-Bus")?;
    let _gone = bus.watch("org.freedesktop.portal.Desktop");
    bus.state().at = at.clone();
    let [who, path, of] = DESK;
    let r = bus.ask([who, path, of, if what == Pick::Save { c"SaveFile" } else { c"OpenFile" }], |m| {
        m.put_text(parent);
        m.put_text(title);
        m.put_list(c"{sv}", || {
            m.put_option("handle_token", c"s", || m.put_text(token));
            if what == Pick::Save { m.put_option("current_name", c"s", || m.put_text(name)); } else if what == Pick::Dir { m.put_option("directory", c"b", || m.put_flag(true)); } else { m.put_option("multiple", c"b", || m.put_flag(true)); }
            if what == Pick::Pictures { m.put_option("filters", c"a(sa(us))", || m.put_list(c"(sa(us))", || m.put_tuple(c"sa(us)", || { m.put_text("图片"); m.put_list(c"(us)", || for g in ["image/png", "image/jpeg", "image/webp", "image/gif"] { m.put_tuple(c"us", || { m.put_number(1); m.put_text(g); }); }); }))); }
        });
    })?;
    if r.text_of(b'o').is_some_and(|p| p != at) { return Err("portal".into()); }
    // By the name nobody else can have. Nothing that came meanwhile has been looked at yet.
    bus.state().who = r.sender();
    drop(r);
    loop {
        bus.process()?;
        if let Some(a) = bus.state().answer.take() { return Ok(a); }
        let (mut fd, _) = bus.wants();
        // SAFETY: one of ours, and the connection is open.
        unsafe { libc::poll(&mut fd, 1, -1); }
    }
}
