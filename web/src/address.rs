//! What's written where the address is.

/// An address, or words to be looked for. `search` has %s where they go.
pub fn read(s: &str, search: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() { return None; }
    if let Some(p) = s.strip_prefix("~/") { return Some(file(&format!("{}/{p}", std::env::var("HOME").unwrap_or_default()))); }
    if s.starts_with('/') { return Some(file(s)); }
    let low = s.to_ascii_lowercase();
    // What runs in the page as if it had written that itself. Nobody who's told to put it here means well.
    if low.starts_with("javascript:") { return None; }
    if ["http://", "https://", "file://", "about:", "data:", "chrome://", "view-source:", "blob:"].iter().any(|p| low.starts_with(p)) { return Some(s.into()); }
    let host = s.split(['/', '?', '#']).next().unwrap_or(s);
    let (name, port) = host.rsplit_once(':').map_or((host, None), |(n, p)| (n, Some(p)));
    let right = port.is_none_or(|p| p.parse::<u16>().is_ok());
    if right && !s.contains(char::is_whitespace) {
        if is_near(name) { return Some(format!("http://{s}")); }
        let end = name.rsplit('.').next().unwrap_or_default();
        let whole = !name.contains("..") && !name.starts_with('.') && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '.');
        if whole && name.contains('.') && end.chars().count() >= 2 && end.chars().any(char::is_alphabetic) || name.parse::<std::net::Ipv4Addr>().is_ok() || port.is_some() && whole { return Some(format!("https://{s}")); }
    }
    Some(search.replace("%s", &quote(s)))
}
/// It's this computer, or one in the same house.
pub fn is_near(name: &str) -> bool {
    name == "localhost" || name.ends_with(".localhost") || name == "[::1]" || name.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback() || a.is_private() || a.is_unspecified())
}
/// The name in an address, without who and which port.
pub fn host(u: &str) -> &str {
    let r = u.split_once("://").map_or("", |r| r.1).split(['/', '?', '#']).next().unwrap_or_default();
    let r = r.rsplit_once('@').map_or(r, |r| r.1);
    if r.starts_with('[') { return r.find(']').map_or(r, |i| &r[..=i]); }
    r.rsplit_once(':').map_or(r, |r| r.0)
}
/// Something that's being made on this computer: a file, or what runs here.
pub fn is_own(u: &str) -> bool {
    let h = host(u);
    u.starts_with("file://") || (u.starts_with("http://") || u.starts_with("https://")) && (h == "localhost" || h.ends_with(".localhost") || h == "[::1]" || h.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback()))
}
fn quote(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else if b == b' ' { "+".into() } else { format!("%{b:02X}") }).collect() }
fn file(p: &str) -> String { format!("file://{}", p.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses_are_told_from_words() {
        let r = |s: &str| read(s, "https://s/?q=%s").unwrap_or_default();
        assert_eq!(r("localhost:3000/a"), "http://localhost:3000/a");
        assert_eq!(r("192.168.1.4"), "http://192.168.1.4");
        assert_eq!(r("example.com"), "https://example.com");
        assert_eq!(r("中文.com/x y"), "https://s/?q=%E4%B8%AD%E6%96%87.com%2Fx+y");
        assert_eq!(r("box:8080"), "https://box:8080");
        assert_eq!(r("1.5"), "https://s/?q=1.5");
        assert_eq!(r("什么是 a.b"), "https://s/?q=%E4%BB%80%E4%B9%88%E6%98%AF+a.b");
        assert_eq!(r("a: b"), "https://s/?q=a%3A+b");
        assert_eq!(r("/tmp/a b#.html"), "file:///tmp/a%20b%23.html");
        assert_eq!(r("about:blank"), "about:blank");
        assert_eq!(r(" JavaScript:alert(1)"), "");
    }
    #[test]
    fn hosts() {
        assert_eq!([host("https://a@b.c:80/x"), host("http://[::1]:3/"), host("file:///a"), host("about:blank")], ["b.c", "[::1]", "", ""]);
        assert!(is_own("http://localhost:5173/") && is_own("http://127.0.0.1/") && is_own("file:///a.html") && is_own("http://[::1]:80/"));
        assert!(!is_own("https://localhost.evil.com/") && !is_own("https://a.b/?http://localhost") && !is_own("http://localhost@evil.com/") && !is_own("http://192.168.1.1/") && !is_own("data:text/html,x"));
    }
}
