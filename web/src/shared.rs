//! The memory in which frames are handed to the window. It's a file without a name that both have mapped. Its pages only exist once
//! something is written there, so it can have room for the largest frame from the start, and nothing has to move when that grows.

use std::os::fd::RawFd;
use std::sync::atomic::{AtomicU32, Ordering::{Acquire, Release}};

/// So many frames, each with this much room, after a page that says which ones are in use. `src/web.rs` of the window has the same numbers.
pub const SLOTS: usize = 3;
pub const ROOM: usize = 64 << 20;
pub const HEAD: usize = 4096;
/// No side is longer than this.
pub const SIDE: usize = 4096;

pub struct Shared { at: *mut u8, fd: RawFd, /** How much of each has been written to. */ used: [usize; SLOTS] }
// SAFETY: only one thread writes, and what the window reads it was given by the flags.
unsafe impl Send for Shared {}
impl Shared {
    pub fn open(fd: RawFd) -> Result<Self, String> {
        let len = HEAD + ROOM * SLOTS;
        // SAFETY: a new mapping of a file whose size is checked first.
        unsafe {
            let mut s: libc::stat = std::mem::zeroed();
            if libc::fstat(fd, &mut s) != 0 || (s.st_size as usize) < len { return Err("no room for frames".into()); }
            let at = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_SHARED, fd, 0);
            if at == libc::MAP_FAILED { return Err(std::io::Error::last_os_error().to_string()); }
            Ok(Shared { at: at.cast(), fd, used: [0; SLOTS] })
        }
    }
    fn flag(&self, i: usize) -> &AtomicU32 { unsafe { &*self.at.add(i * 4).cast::<AtomicU32>() } }
    /// One that the window doesn't have.
    pub fn free(&self) -> Option<usize> { (0..SLOTS).find(|i| self.flag(*i).load(Acquire) == 0) }
    /// The place for `len` bytes in it.
    pub fn slot(&mut self, i: usize, len: usize) -> &mut [u8] {
        let len = len.min(ROOM);
        let page = |n: usize| n.next_multiple_of(4096);
        // What a larger frame has left there isn't kept.
        if page(len) < self.used[i] { unsafe { libc::fallocate(self.fd, libc::FALLOC_FL_PUNCH_HOLE | libc::FALLOC_FL_KEEP_SIZE, (HEAD + i * ROOM + page(len)) as i64, (self.used[i] - page(len)) as i64); } }
        self.used[i] = page(len);
        // SAFETY: inside the mapping, and nobody else has it now.
        unsafe { std::slice::from_raw_parts_mut(self.at.add(HEAD + i * ROOM), len) }
    }
    /// It's the window's from now on, until that sets the flag back.
    pub fn give(&self, i: usize) { self.flag(i).store(1, Release); }
}
