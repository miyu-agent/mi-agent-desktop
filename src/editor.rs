//! Opens a file at a line, if the user's program for such files is one that can be told where to go.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a program is called with to go to a line. None if it isn't known to.
fn told(program: &str, p: &Path, line: u32) -> Option<Vec<OsString>> {
    let with = |end: String| { let mut s = p.as_os_str().to_owned(); s.push(end); s };
    let own = || p.as_os_str().to_owned();
    Some(match program {
        "winc" | "zed" | "zeditor" | "zedit" | "subl" | "sublime_text" | "lapce" | "pulsar" | "atom" => vec![with(format!(":{line}"))],
        "code" | "code-oss" | "codium" | "vscodium" | "code-insiders" | "cursor" | "windsurf" | "trae" => vec!["-g".into(), with(format!(":{line}"))],
        "kate" | "kwrite" => vec!["-l".into(), line.to_string().into(), own()],
        "gnome-text-editor" | "gedit" | "xed" | "pluma" | "geany" | "mousepad" | "gvim" | "neovide" | "emacs" | "emacsclient" => vec![format!("+{line}").into(), own()],
        "idea" | "pycharm" | "clion" | "webstorm" | "goland" | "rustrover" | "rider" | "phpstorm" | "rubymine" | "studio" => vec!["--line".into(), line.to_string().into(), own()],
        _ => return None,
    })
}
/// The program a line of an app's file starts, if nothing else has to come before it.
fn program(exec: &str) -> Option<String> {
    let mut v = exec.split_whitespace().map(|s| s.trim_matches('"'));
    let mut p = v.next()?;
    // `env A=b program`
    if p.rsplit('/').next() == Some("env") { p = v.find(|s| !s.contains('=') && !s.starts_with('-'))?; }
    Some(p.to_owned())
}
/// The app that opens such files, by its own file. The desktop is asked, as other programs do it.
fn usual(mime: &str) -> Option<PathBuf> {
    let o = Command::new("gio").args(["mime", mime]).env("LC_ALL", "C").output().ok()?;
    let id = String::from_utf8_lossy(&o.stdout).lines().next()?.rsplit_once(": ").map(|l| l.1.trim().to_owned()).filter(|s| s.ends_with(".desktop"))?;
    qingqi::data_dirs().into_iter().map(|d| d.join("applications").join(&id)).find(|p| p.is_file())
}
fn starts(app: &Path) -> Option<String> {
    let s = std::fs::read_to_string(app).ok()?;
    let mut v = s.split_once("[Desktop Entry]")?.1.lines().skip(1).take_while(|l| !l.starts_with('[')).filter_map(|l| l.split_once('=')).map(|(k, v)| (k.trim(), v.trim()));
    // One in a terminal needs a terminal, and which one isn't known here.
    let (mut exec, mut shell) = (None, false);
    for (k, x) in v.by_ref() { match k { "Exec" => exec = program(x), "Terminal" => shell = x == "true", _ => {} } }
    exec.filter(|_| !shell)
}
/// Opens it there. `with` is what LiteMiyu was told to open files with. If neither that nor the user's own program can go to a line, the file is just opened.
pub fn open(with: &str, p: &Path, line: u32) -> Result<(), String> {
    let named = |s: &str| s.rsplit('/').next().unwrap_or_default().to_owned();
    let own = program(with);
    let usual = || { let m = p.file_name().map_or("text/plain", |n| qingqi::mime::of_name(&n.to_string_lossy())); usual(if m == "application/octet-stream" { "text/plain" } else { m }).and_then(|a| starts(&a)) };
    let run = match own { Some(o) if told(&named(&o), p, line).is_some() => Some(o), Some(_) => None, None => usual() };
    match run.and_then(|r| Some((told(&named(&r), p, line)?, r))) { Some((a, r)) => qingqi::apps::spawn(Command::new(r).args(a)), None => crate::paths::show(with, p).map(|_| ()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_is_told_in_its_own_way() {
        let t = |s: &str| told(s, Path::new("/a b/c.rs"), 12).map(|v| v.iter().map(|s| s.to_string_lossy().into_owned()).collect::<Vec<_>>().join("|"));
        assert_eq!(["winc", "code", "kate", "gnome-text-editor", "nano"].map(t), [Some("/a b/c.rs:12"), Some("-g|/a b/c.rs:12"), Some("-l|12|/a b/c.rs"), Some("+12|/a b/c.rs"), None].map(|s| s.map(str::to_owned)));
        assert_eq!(["winc %F", "/usr/bin/code --unity-launch %F", "env A=b C=d zeditor %U", "\"/opt/x\" %f"].map(program), ["winc", "/usr/bin/code", "zeditor", "/opt/x"].map(|s| Some(s.to_owned())));
        assert_eq!(program(""), None);
        let d = std::env::temp_dir().join(format!("lmd-app-{}.desktop", std::process::id()));
        let of = |s: &str| { std::fs::write(&d, s).unwrap(); starts(&d) };
        assert_eq!(of("[Desktop Entry]\nName=x\nExec=winc %F\n[Desktop Action a]\nExec=other"), Some("winc".into()));
        assert_eq!(of("[Desktop Entry]\nExec=nvim %F\nTerminal=true\n"), None);
        std::fs::remove_file(d).unwrap();
    }
}
