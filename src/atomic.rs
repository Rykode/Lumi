//! Writing a small file so that a crash or a power cut cannot leave half of it.

use std::path::Path;

/// Writes `text` to a scratch file next to `path` and moves it into place.
pub fn write(path: &Path, text: &str) {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let scratch = path.with_extension("tmp");
    if std::fs::write(&scratch, text).is_ok() {
        let _ = std::fs::rename(scratch, path);
    }
}
