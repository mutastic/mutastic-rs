//! Two tests of a file beside them, which they find by its whole path. A mutant that empties it
//! fails both from then on, mutant or not, and in a clean copy of the directory too.

use std::path::Path;

const NOTES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/notes.txt");

#[test]
fn an_empty_note_changes_nothing() {
    let notes = Path::new(NOTES);
    notes::add("", notes).unwrap();
    assert_eq!(notes::words(notes).unwrap(), 3);
}

#[test]
fn the_notes_have_words() {
    assert_eq!(notes::words(Path::new(NOTES)).unwrap(), 3);
}
