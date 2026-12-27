//! Italian and English. Each text is written beside its translation.
use std::sync::atomic::{AtomicBool, Ordering};
static ENGLISH: AtomicBool = AtomicBool::new(false);
pub fn set_english(on: bool) {
    ENGLISH.store(on, Ordering::Relaxed);
}
pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}
pub fn t<'a>(it: &'a str, en: &'a str) -> &'a str {
    if english() {
        en
    } else {
        it
    }
}
/// Size of a download: `590 KB`, `2,4 MB`.
pub fn size(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.0;
    if kb < 1000.0 {
        return format!("{} KB", kb.ceil());
    }
    let text = format!("{:.1} MB", kb / 1024.0);
    if english() {
        text
    } else {
        text.replace('.', ",")
    }
}
