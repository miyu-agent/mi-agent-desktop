//! What the window is told, a line at a time.

use std::io::Write;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct Out(Arc<Mutex<Box<dyn Write + Send>>>);
impl Out {
    pub fn new(w: impl Write + Send + 'static) -> Self { Out(Arc::new(Mutex::new(Box::new(w)))) }
    /// If it's gone, so is what it's told through, and that's seen where it's listened to.
    pub fn say(&self, v: &serde_json::Value) { let mut l = v.to_string(); l.push('\n'); let mut o = self.0.lock().unwrap(); o.write_all(l.as_bytes()).and_then(|()| o.flush()).ok(); }
}
