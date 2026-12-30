//! What's sent along with a message: pictures as they are, other files as where they are.

use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::pics;
use crate::talk::{File, PICTURE};
use crate::words::tr;

/// How large a picture may be, which LiteMiyu says.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Limit { pub bytes: usize, pub side: u32 }
impl Default for Limit { fn default() -> Self { Limit { bytes: 5 << 20, side: 2000 } } }

/// One of them, with the block of the message that it is.
#[derive(Clone, PartialEq, Debug)]
pub struct Added { pub file: File, pub block: Value }

fn base64(b: &[u8]) -> String {
    const OF: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { OF[(n >> (18 - i * 6)) as usize & 63] as char } else { '=' }); }
    }
    s
}
/// What kind of picture it is, and how large, if it's one that models can see.
pub fn picture(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    let be = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?));
    let le = |i: usize, n: usize| Some(b.get(i..i + n)?.iter().rev().fold(0u32, |a, b| a << 8 | *b as u32));
    if b.starts_with(b"\x89PNG\r\n\x1a\n") { return Some(("image/png", be(16)?, be(20)?)); }
    if b.starts_with(b"GIF8") { return Some(("image/gif", le(6, 2)?, le(8, 2)?)); }
    if b.starts_with(b"RIFF") && b.get(8..12)? == b"WEBP" {
        return match b.get(12..16)? {
            b"VP8 " => Some(("image/webp", le(26, 2)? & 0x3fff, le(28, 2)? & 0x3fff)),
            b"VP8L" => { let v = le(21, 4)?; Some(("image/webp", (v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1)) }
            b"VP8X" => Some(("image/webp", le(24, 3)? + 1, le(27, 3)? + 1)),
            _ => None,
        };
    }
    if b.starts_with(&[0xff, 0xd8]) {
        let mut i = 2;
        loop {
            while *b.get(i)? == 0xff && *b.get(i + 1)? == 0xff { i += 1; }
            if *b.get(i)? != 0xff { return None; }
            let (k, n) = (*b.get(i + 1)?, u16::from_be_bytes(b.get(i + 2..i + 4)?.try_into().ok()?) as usize);
            if matches!(k, 0xc0..=0xcf) && !matches!(k, 0xc4 | 0xc8 | 0xcc) { let v = |j: usize| Some(u16::from_be_bytes(b.get(j..j + 2)?.try_into().ok()?) as u32); return Some(("image/jpeg", v(i + 7)?, v(i + 5)?)); }
            i += 2 + n;
        }
    }
    None
}

/// A picture that's only in memory. One that's too large is made smaller, if there's a program that can.
pub fn paste(b: Vec<u8>, l: Limit) -> Result<Added, String> { shown(PICTURE.into(), b, l, None) }
/// `at` is the file it's in. One that's in none gets one, so that it can be looked at.
fn shown(name: String, b: Vec<u8>, l: Limit, at: Option<&Path>) -> Result<Added, String> {
    let (kind, w, h) = picture(&b).ok_or(tr("不是可以发送的图片格式"))?;
    let (b, kind) = if w.max(h) > l.side || b.len() > l.bytes { (smaller(&b, l)?, "image/jpeg") } else { (b, kind) };
    let src = at.map(Path::to_path_buf).or_else(|| pics::keep(&b));
    Ok(Added { file: File { name, picture: true, src }, block: json!({"type": "image", "mimeType": kind, "data": base64(&b)}) })
}
fn smaller(b: &[u8], l: Limit) -> Result<Vec<u8>, String> {
    use std::io::Write;
    let no = || tr!("图片太大，最多 {} 像素、{} MB", l.side, l.bytes >> 20);
    // It's read as what it was found to be, whatever else that program would take it for.
    let from = match picture(b).ok_or_else(no)?.0 { "image/png" => "png:-", "image/gif" => "gif:-[0]", "image/webp" => "webp:-", _ => "jpeg:-" };
    let mut c = Command::new("magick").args([from, "-resize", &format!("{0}x{0}>", l.side), "-background", "white", "-flatten", "-quality", "88", "jpeg:-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|_| no())?;
    let (mut i, b) = (c.stdin.take().unwrap(), b.to_vec());
    let t = std::thread::spawn(move || { i.write_all(&b).ok(); });
    let o = c.wait_with_output().map_err(|_| no())?;
    t.join().ok();
    let ok = o.status.success() && o.stdout.len() <= l.bytes && picture(&o.stdout).is_some_and(|p| p.1.max(p.2) <= l.side);
    if ok { Ok(o.stdout) } else { Err(no()) }
}
/// A file: its picture if it is one, and otherwise where it is.
pub fn add(p: &Path, l: Limit) -> Result<Added, String> {
    let name = p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    let m = std::fs::metadata(p).map_err(|_| tr!("读取不了 {}", name))?;
    let kind = p.extension().map(|e| e.to_string_lossy().to_lowercase());
    // So much is read before it's known whether it's one. A larger one would take long to send in any size.
    if m.is_file() && m.len() < 64 << 20 && matches!(kind.as_deref(), Some("png" | "jpg" | "jpeg" | "gif" | "webp")) && let Ok(b) = std::fs::read(p) && let Ok(a) = shown(name.clone(), b, l, Some(p)) { return Ok(a); }
    Ok(Added { file: File { name: name.clone(), picture: false, src: Some(p.into()) }, block: json!({"type": "resource_link", "name": name, "uri": qingqi::to_uri(p)}) })
}
/// What's in a message that comes back.
pub fn back(v: &Value) -> Option<Added> {
    let name = v["name"].as_str().unwrap_or(PICTURE);
    match v["type"].as_str()? { "resource_link" => Some(Added { file: File { name: name.into(), picture: v["mimeType"].as_str().is_some_and(|m| m.starts_with("image/")), src: v["uri"].as_str().and_then(qingqi::from_uri) }, block: v.clone() }), "image" => Some(Added { file: File { name: PICTURE.into(), picture: true, src: None }, block: v.clone() }), _ => None }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x0b\xb8\0\0\0\x02\x08\x02\0\0\0";
    #[test]
    fn pictures_are_known_by_what_they_hold() {
        assert_eq!(picture(PNG), Some(("image/png", 3000, 2)));
        assert_eq!(picture(b"GIF89a\x05\x00\x06\x01"), Some(("image/gif", 5, 262)));
        assert_eq!(picture(&[0xff, 0xd8, 0xff, 0xe0, 0, 4, 0, 0, 0xff, 0xc0, 0, 17, 8, 0, 9, 1, 0]), Some(("image/jpeg", 256, 9)));
        for n in 0..PNG.len() - 5 { assert!(picture(&PNG[..n]).is_none()); }
        assert!(picture(b"hello").is_none() && picture(&[0xff, 0xd8, 0xff, 0xff]).is_none() && picture(&[0xff, 0xd8, 0, 0]).is_none());
        assert_eq!([base64(b""), base64(b"a"), base64(b"ab"), base64(b"abc"), base64(b"abcd")], ["", "YQ==", "YWI=", "YWJj", "YWJjZA=="]);
    }
    #[test]
    fn other_files_are_only_named() {
        let d = std::env::temp_dir().join(format!("lmd-files-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("说 明.txt");
        std::fs::write(&p, "x").unwrap();
        let a = add(&p, Limit::default()).unwrap();
        assert_eq!((a.file.name.as_str(), a.block["type"].as_str()), ("说 明.txt", Some("resource_link")));
        assert!(a.block["uri"].as_str().unwrap().ends_with("%20%E6%98%8E.txt") && back(&a.block) == Some(a));
        // One that only says it's a picture is a file like others.
        let q = d.join("x.png");
        std::fs::write(&q, "x").unwrap();
        assert!(!add(&q, Limit::default()).unwrap().file.picture && add(&d.join("no"), Limit::default()).is_err() && !add(&d, Limit::default()).unwrap().file.picture);
        std::fs::remove_dir_all(d).unwrap();
        assert!(paste(b"x".to_vec(), Limit::default()).is_err());
    }
}
