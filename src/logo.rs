//! What stands before the name of a file and says of what kind it is.

use crate::app::App;
use crate::signs::Sign;
use crate::view::El;

impl App {
    pub fn logo(&self, path: &str, size: f32) -> El {
        let _ = path;
        self.sign(Sign::File, size, self.tone.faint)
    }
}
