//! What a key is called in a page. Where it is on the keyboard is taken from an American one, as only what it means reaches us.

pub struct Key { pub key: String, pub code: String, pub number: u32, pub text: String }

const SIGNS: &[(char, char, &str, u32)] = &[('-', '_', "Minus", 189), ('=', '+', "Equal", 187), ('[', '{', "BracketLeft", 219), (']', '}', "BracketRight", 221), ('\\', '|', "Backslash", 220), (';', ':', "Semicolon", 186), ('\'', '"', "Quote", 222), ('`', '~', "Backquote", 192), (',', '<', "Comma", 188), ('.', '>', "Period", 190), ('/', '?', "Slash", 191)];
/// A letter, digit or sign. None for one that no key has by itself.
pub fn sign(c: char) -> Option<Key> {
    let of = |code: String, number| Some(Key { key: c.into(), code, number, text: c.into() });
    if c.is_ascii_alphabetic() { let u = c.to_ascii_uppercase(); return of(format!("Key{u}"), u as u32); }
    if c == ' ' { return of("Space".into(), 32); }
    if let Some(n) = c.to_digit(10).or_else(|| ")!@#$%^&*(".find(c).map(|n| n as u32)) { return of(format!("Digit{n}"), 48 + n); }
    SIGNS.iter().find(|s| s.0 == c || s.1 == c).and_then(|s| of(s.2.into(), s.3))
}
/// One with a name, as both the window and the AI say it.
pub fn named(n: &str) -> Option<Key> {
    let of = |key: &str, code: &str, number, text: &str| Some(Key { key: key.into(), code: code.into(), number, text: text.into() });
    if let Some(f) = n.strip_prefix('F').and_then(|f| f.parse::<u32>().ok()).filter(|f| (1..=24).contains(f)) { return of(n, n, 111 + f, ""); }
    match n {
        "Enter" | "Return" => of("Enter", "Enter", 13, "\r"), "Escape" | "Esc" => of("Escape", "Escape", 27, ""), "Tab" => of("Tab", "Tab", 9, ""), "Backspace" => of("Backspace", "Backspace", 8, ""), "Delete" => of("Delete", "Delete", 46, ""),
        "Left" | "ArrowLeft" => of("ArrowLeft", "ArrowLeft", 37, ""), "Up" | "ArrowUp" => of("ArrowUp", "ArrowUp", 38, ""), "Right" | "ArrowRight" => of("ArrowRight", "ArrowRight", 39, ""), "Down" | "ArrowDown" => of("ArrowDown", "ArrowDown", 40, ""),
        "Home" => of("Home", "Home", 36, ""), "End" => of("End", "End", 35, ""), "PageUp" => of("PageUp", "PageUp", 33, ""), "PageDown" => of("PageDown", "PageDown", 34, ""), "Menu" => of("ContextMenu", "ContextMenu", 93, ""),
        "Space" => sign(' '), "Shift" => of("Shift", "ShiftLeft", 16, ""), "Control" => of("Control", "ControlLeft", 17, ""), "Alt" => of("Alt", "AltLeft", 18, ""), "Meta" => of("Meta", "MetaLeft", 91, ""),
        _ => { let mut c = n.chars(); let f = c.next()?; if c.next().is_some() { None } else { sign(f) } }
    }
}
/// Alt, Ctrl, the one with the logo, and Shift, as Chrome counts them.
pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const META: u32 = 4;
pub const SHIFT: u32 = 8;
/// Like `Ctrl+Shift+A`.
pub fn chord(s: &str) -> Option<(Key, u32)> {
    let (mut m, mut rest) = (0, s);
    while let Some((a, b)) = rest.split_once('+').filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
        m |= match a { "Ctrl" | "Control" => CTRL, "Shift" => SHIFT, "Alt" => ALT, "Meta" | "Super" => META, _ => return None };
        rest = b;
    }
    let mut k = named(rest)?;
    if m & SHIFT != 0 && k.key.len() == 1 { k.key = k.key.to_uppercase(); k.text = k.key.clone(); }
    if m & (CTRL | ALT | META) != 0 { k.text.clear(); }
    Some((k, m))
}
/// What Chrome is told of it.
pub fn event(k: &Key, mods: u32, down: bool, again: bool) -> serde_json::Value {
    let mut v = serde_json::json!({ "type": if !down { "keyUp" } else if k.text.is_empty() { "rawKeyDown" } else { "keyDown" }, "key": k.key, "code": k.code, "windowsVirtualKeyCode": k.number, "nativeVirtualKeyCode": k.number, "modifiers": mods });
    if down && !k.text.is_empty() { v["text"] = k.text.as_str().into(); v["unmodifiedText"] = k.text.as_str().into(); }
    if again { v["autoRepeat"] = true.into(); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keys_have_their_names() {
        let of = |k: Key| (k.key, k.code, k.number, k.text);
        let is = |a: &str, b: &str, n: u32, t: &str| (a.to_string(), b.to_string(), n, t.to_string());
        assert_eq!(of(sign('A').unwrap()), is("A", "KeyA", 65, "A"));
        assert_eq!(of(sign('!').unwrap()), is("!", "Digit1", 49, "!"));
        assert_eq!(of(sign('?').unwrap()), is("?", "Slash", 191, "?"));
        assert!(sign('好').is_none() && named("Nothing").is_none());
        let (k, m) = chord("Ctrl+Shift+a").unwrap();
        assert_eq!((of(k), m), (is("A", "KeyA", 65, ""), CTRL | SHIFT));
        assert_eq!(chord("Ctrl++").unwrap().0.key, "+");
        assert_eq!(chord("+").unwrap().1, 0);
        assert_eq!(named("F12").unwrap().number, 123);
        assert!(chord("Ctrl+").is_none());
    }
}
