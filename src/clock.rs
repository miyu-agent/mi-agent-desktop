//! What time it is, for what goes by how soon one thing comes after another. A test can hold it still, so that it doesn't matter how busy the machine is.

use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(not(test))]
pub fn now() -> std::time::Instant { std::time::Instant::now() }
/// The same as a date, in milliseconds.
#[cfg(not(test))]
pub fn date() -> f64 { today() }
fn today() -> f64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1e3) }
#[cfg(test)]
pub use held::{date, now};
#[cfg(test)]
pub mod held {
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    thread_local! { static AT: Cell<Option<(Instant, f64)>> = const { Cell::new(None) }; }
    pub fn now() -> Instant { AT.get().map_or_else(Instant::now, |t| t.0) }
    pub fn date() -> f64 { AT.get().map_or_else(super::today, |t| t.1) }
    /// As long as this is there, time only passes in this thread when it's told to.
    pub struct Clock(());
    impl Clock {
        pub fn hold() -> Clock { AT.set(Some((Instant::now(), super::today()))); Clock(()) }
        pub fn pass(&self, d: Duration) { AT.set(AT.get().map(|t| (t.0 + d, t.1 + d.as_secs_f64() * 1e3))); }
    }
    impl Drop for Clock { fn drop(&mut self) { AT.set(None); } }
}
