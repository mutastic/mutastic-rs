//! Notes added to a file by its path. A mutant that writes an empty note empties the file.

use std::path::Path;

/// Writes `note` to the file at `path`, unless it's empty.
pub fn add(note: &str, path: &Path) -> std::io::Result<()> {
    if note.is_empty() {
        return Ok(());
    }
    std::fs::write(path, note)
}

/// How many words the file at `path` holds.
pub fn words(path: &Path) -> std::io::Result<usize> {
    Ok(std::fs::read_to_string(path)?.split_whitespace().count())
}
