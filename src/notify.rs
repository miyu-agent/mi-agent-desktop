//! Has the desktop say something while nobody looks at the window.

use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::io::{Read, Write};
use std::process::{Command, Stdio};
use std::ptr::null_mut;

/// Says this. A process of its own does it, as the library for that would stay with us otherwise, and nobody waits for it.
pub fn send(title: &str, about: &str) {
    let mut c = Command::new("/proc/self/exe");
    let Ok(mut c) = c.arg("--notify").stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn() else { return };
    // What a session is called may be private, and what's in the arguments can be seen by everybody.
    let said = format!("{title}\0{about}");
    let mut to = c.stdin.take().unwrap();
    std::thread::spawn(move || { to.write_all(said.as_bytes()).ok(); drop(to); c.wait().ok(); });
}
/// That process.
pub fn serve() {
    let mut s = String::new();
    std::io::stdin().take(1 << 16).read_to_string(&mut s).ok();
    let (title, about) = s.split_once('\0').unwrap_or((&s, ""));
    std::process::exit(show(title.trim(), about).is_none() as i32);
}
/// What's below the title may be read as markup.
fn plain(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }
fn show(title: &str, about: &str) -> Option<()> {
    type P = *mut c_void;
    let (title, about) = (CString::new(if title.is_empty() { crate::own::SHOWN } else { title }).ok()?, CString::new(plain(about)).ok()?);
    let text = |s: &'static CStr| s.as_ptr();
    // SAFETY: the types are those of sd-bus.h, and what comes after them is what they say.
    unsafe {
        let lib = libc::dlopen(c"libsystemd.so.0".as_ptr(), libc::RTLD_NOW);
        if lib.is_null() { return None; }
        let of = |n: &CStr| Some(libc::dlsym(lib, n.as_ptr())).filter(|p| !p.is_null());
        let open = std::mem::transmute::<P, unsafe extern "C" fn(*mut P) -> c_int>(of(c"sd_bus_open_user")?);
        let call = std::mem::transmute::<P, unsafe extern "C" fn(P, *const c_char, *const c_char, *const c_char, *const c_char, P, *mut P, *const c_char, ...) -> c_int>(of(c"sd_bus_call_method")?);
        let mut bus = null_mut();
        if open(&mut bus) < 0 { return None; }
        let r = call(bus, text(c"org.freedesktop.Notifications"), text(c"/org/freedesktop/Notifications"), text(c"org.freedesktop.Notifications"), text(c"Notify"), null_mut(), null_mut(), text(c"susssasa{sv}i"),
            text(c"mi agent"), 0u32, text(c"mi-agent-desktop"), title.as_ptr(), about.as_ptr(), 0u32, 1u32, text(c"desktop-entry"), text(c"s"), text(c"mi-agent-desktop"), -1i32);
        (r >= 0).then_some(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_in_it_is_markup() { assert_eq!(super::plain("a < b & <b>c"), "a &lt; b &amp; &lt;b&gt;c"); }
}
