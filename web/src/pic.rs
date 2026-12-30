//! Turning what Chrome sends into pixels. The libraries for that are there wherever Chrome is, and are loaded once they're needed.

use std::ffi::{CStr, c_char, c_int, c_uchar, c_ulong, c_void};
type P = *mut c_void;

struct Lib(P);
impl Lib {
    fn open(names: &[&CStr]) -> Option<Self> { names.iter().map(|n| unsafe { libc::dlopen(n.as_ptr(), libc::RTLD_NOW) }).find(|h| !h.is_null()).map(Lib) }
    fn get(&self, n: &CStr) -> Option<P> { let p = unsafe { libc::dlsym(self.0, n.as_ptr()) }; (!p.is_null()).then_some(p) }
}
macro_rules! get { ($l:expr, $n:literal, $t:ty) => { unsafe { std::mem::transmute::<P, $t>($l.get($n)?) } } }

type Header = unsafe extern "C" fn(P, *const c_uchar, c_ulong, *mut c_int, *mut c_int, *mut c_int, *mut c_int) -> c_int;
type Decompress = unsafe extern "C" fn(P, *const c_uchar, c_ulong, *mut c_uchar, c_int, c_int, c_int, c_int, c_int) -> c_int;
type Compress = unsafe extern "C" fn(P, *const c_uchar, c_int, c_int, c_int, c_int, *mut *mut c_uchar, *mut c_ulong, c_int, c_int, c_int) -> c_int;

/// JPEG, by libjpeg-turbo.
pub struct Jpeg { from: P, to: P, header: Header, decompress: Decompress, compress: Compress, free: unsafe extern "C" fn(*mut c_uchar), end: unsafe extern "C" fn(P) -> c_int }
// SAFETY: its handles belong to no thread, and `&mut` keeps it to one at a time.
unsafe impl Send for Jpeg {}
const BGRA: c_int = 8;
impl Jpeg {
    pub fn open() -> Option<Self> {
        let l = Lib::open(&[c"libturbojpeg.so.0", c"libturbojpeg.so"])?;
        let (a, b) = (get!(l, c"tjInitDecompress", unsafe extern "C" fn() -> P), get!(l, c"tjInitCompress", unsafe extern "C" fn() -> P));
        let j = Jpeg { from: unsafe { a() }, to: unsafe { b() }, header: get!(l, c"tjDecompressHeader3", Header), decompress: get!(l, c"tjDecompress2", Decompress), compress: get!(l, c"tjCompress2", Compress), free: get!(l, c"tjFree", unsafe extern "C" fn(*mut c_uchar)), end: get!(l, c"tjDestroy", unsafe extern "C" fn(P) -> c_int) };
        (!j.from.is_null() && !j.to.is_null()).then_some(j)
    }
    pub fn size(&mut self, b: &[u8]) -> Option<(usize, usize)> {
        let (mut w, mut h, mut s, mut c) = (0, 0, 0, 0);
        // SAFETY: the length goes with the bytes.
        let ok = unsafe { (self.header)(self.from, b.as_ptr(), b.len() as c_ulong, &mut w, &mut h, &mut s, &mut c) } == 0;
        (ok && w > 0 && h > 0).then_some((w as usize, h as usize))
    }
    /// Into rows of `w` pixels without space between them. Smaller sizes have to be eighths of the full one.
    pub fn read(&mut self, b: &[u8], (w, h): (usize, usize), to: &mut [u8]) -> bool {
        if to.len() < w * h * 4 { return false; }
        // SAFETY: there's room for all of it.
        unsafe { (self.decompress)(self.from, b.as_ptr(), b.len() as c_ulong, to.as_mut_ptr(), w as c_int, 0, h as c_int, BGRA, 0) == 0 }
    }
    pub fn write(&mut self, px: &[u8], (w, h): (usize, usize), quality: i32) -> Option<Vec<u8>> {
        if px.len() < w * h * 4 { return None; }
        let (mut at, mut n) = (std::ptr::null_mut(), 0);
        // SAFETY: the library allocates what it returns, and frees it again.
        unsafe {
            let ok = (self.compress)(self.to, px.as_ptr(), w as c_int, 0, h as c_int, BGRA, &mut at, &mut n, 0, quality, 0) == 0;
            let v = (ok && !at.is_null()).then(|| std::slice::from_raw_parts(at, n as usize).to_vec());
            if !at.is_null() { (self.free)(at); }
            v
        }
    }
    /// The same picture with no side longer than `most`, and how much smaller it has become.
    pub fn shrink(&mut self, b: Vec<u8>, most: usize) -> Option<(Vec<u8>, usize, usize, f64)> {
        let (w, h) = self.size(&b)?;
        if w.max(h) <= most { return Some((b, w, h, 1.0)); }
        let by = (1..8).rev().find(|n| (w.max(h) * n).div_ceil(8) <= most)?;
        let (sw, sh) = ((w * by).div_ceil(8), (h * by).div_ceil(8));
        let mut px = vec![0; sw * sh * 4];
        if !self.read(&b, (sw, sh), &mut px) { return None; }
        Some((self.write(&px, (sw, sh), 85)?, sw, sh, sw as f64 / w as f64))
    }
}
impl Drop for Jpeg { fn drop(&mut self) { unsafe { (self.end)(self.from); (self.end)(self.to); } } }

/// As in png.h.
#[repr(C)]
struct Image { opaque: P, version: u32, width: u32, height: u32, format: u32, flags: u32, colors: u32, bad: u32, message: [c_char; 64] }
/// PNG, by libpng.
pub struct Png { begin: unsafe extern "C" fn(*mut Image, *const c_void, usize) -> c_int, finish: unsafe extern "C" fn(*mut Image, *const c_void, *mut c_void, i32, *mut c_void) -> c_int, free: unsafe extern "C" fn(*mut Image) }
impl Png {
    pub fn open() -> Option<Self> {
        let l = Lib::open(&[c"libpng16.so.16", c"libpng16.so"])?;
        Some(Png { begin: get!(l, c"png_image_begin_read_from_memory", unsafe extern "C" fn(*mut Image, *const c_void, usize) -> c_int), finish: get!(l, c"png_image_finish_read", unsafe extern "C" fn(*mut Image, *const c_void, *mut c_void, i32, *mut c_void) -> c_int), free: get!(l, c"png_image_free", unsafe extern "C" fn(*mut Image)) })
    }
    /// Says the size, has `room` find a place for so many bytes, and fills that.
    pub fn read<'a>(&self, b: &[u8], room: impl FnOnce(usize, usize) -> Option<&'a mut [u8]>) -> Option<(usize, usize)> {
        // SAFETY: the structure begins as zeroes with its version, and there's room for all rows.
        unsafe {
            let mut i: Image = std::mem::zeroed();
            i.version = 1;
            if (self.begin)(&mut i, b.as_ptr().cast(), b.len()) == 0 { return None; }
            // Blue first, with a fourth byte.
            i.format = 0x13;
            let (w, h) = (i.width as usize, i.height as usize);
            let to = room(w, h).filter(|t| t.len() >= w * h * 4);
            let Some(to) = to else { (self.free)(&mut i); return None };
            ((self.finish)(&mut i, std::ptr::null(), to.as_mut_ptr().cast(), 0, std::ptr::null_mut()) != 0).then_some((w, h))
        }
    }
}

const fn values() -> [u8; 256] {
    let (mut t, mut i) = ([255u8; 256], 0);
    let a = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    while i < 64 { t[a[i] as usize] = i as u8; i += 1; }
    t
}
static VALUES: [u8; 256] = values();
/// None if there's anything in it that doesn't belong there.
pub fn unbase(s: &[u8]) -> Option<Vec<u8>> {
    let s = s.strip_suffix(b"==").or_else(|| s.strip_suffix(b"=")).unwrap_or(s);
    let mut out = Vec::with_capacity(s.len() / 4 * 3 + 3);
    let mut bad = 0u8;
    let (all, rest) = s.as_chunks::<4>();
    for c in all {
        let v = c.map(|b| VALUES[b as usize]);
        bad |= v[0] | v[1] | v[2] | v[3];
        out.extend_from_slice(&[v[0] << 2 | v[1] >> 4, v[1] << 4 | v[2] >> 2, v[2] << 6 | v[3]]);
    }
    let v: Vec<u8> = rest.iter().map(|b| VALUES[*b as usize]).collect();
    for x in &v { bad |= x; }
    match v[..] { [] => {} [a, b] => out.push(a << 2 | b >> 4), [a, b, c] => out.extend([a << 2 | b >> 4, b << 4 | c >> 2]), _ => return None }
    (bad < 64).then_some(out)
}
pub fn base(b: &[u8]) -> String {
    let a = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { a[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        for n in 0..70usize { let v: Vec<u8> = (0..n).map(|i| (i * 37 + n) as u8).collect(); assert_eq!(unbase(base(&v).as_bytes()).unwrap(), v); }
        assert_eq!(base(b"ab"), "YWI=");
        assert!(unbase(b"ab*d").is_none() && unbase(b"a").is_none());
    }
    #[test]
    fn pictures_keep_their_colours() {
        let Some(mut j) = Jpeg::open() else { return };
        let px: Vec<u8> = (0..64 * 48).flat_map(|_| [200, 100, 20, 255]).collect();
        let b = j.write(&px, (64, 48), 95).unwrap();
        assert_eq!(j.size(&b), Some((64, 48)));
        let mut out = vec![0; px.len()];
        assert!(j.read(&b, (64, 48), &mut out) && out.iter().zip(&px).all(|(a, b)| a.abs_diff(*b) < 6));
        let (_, w, h, by) = j.shrink(b.clone(), 40).unwrap();
        assert_eq!((w, h, by), (40, 30, 0.625));
        assert!(!j.read(&b[..20], (64, 48), &mut out) && j.size(b"nothing").is_none());
    }
}
