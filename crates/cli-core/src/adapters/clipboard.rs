use crate::command::Clipboard;

/// No-op clipboard adapter for tests or environments without clipboard support.
pub struct NoClipboard;

impl Clipboard for NoClipboard {
    fn copy(&self, _text: &str) -> Result<(), String> {
        Err("clipboard unavailable".to_string())
    }
}
