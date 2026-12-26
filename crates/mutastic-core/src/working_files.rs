//! The files in the directory the tests run in, before the coverage pass, to tell which the tests
//! made, changed or deleted there (decision 37). Every worker's tests run in that one directory, so
//! a file the tests keep there by a relative path, as an embedded database keeps its log, is one
//! workers side by side delete or rewrite under each other: a test that fails for that would read
//! as a catch no test made. Such a run's mutants run on one worker.
//!
//! mutastic's own work directory is left out, as are version control's, the packages a JavaScript
//! build fetches, and a build's output (`target`, `.build`). A directory of more than [`MOST`]
//! files isn't compared: nothing is said of it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// The most files listed: past it, the directory isn't compared.
pub const MOST: usize = 50_000;

/// Directories never listed, by name: version control's, the packages a JavaScript build fetches,
/// and the build output of cargo and SwiftPM.
const LEFT_OUT: [&str; 6] = [".git", ".hg", ".svn", "node_modules", "target", ".build"];

/// A file's size and when it was last changed: either differs once it's rewritten.
type Stamp = (u64, Option<SystemTime>);

/// The directory's files when it was first listed.
pub struct WorkingFiles {
    directory: PathBuf,
    own: Vec<PathBuf>,
    before: Option<BTreeMap<String, Stamp>>,
}

impl WorkingFiles {
    /// The files in `directory` now, but for those under `own`, mutastic's work directories.
    pub fn of(directory: &Path, own: &[PathBuf]) -> WorkingFiles {
        let mut files = WorkingFiles {
            directory: directory.to_path_buf(),
            own: own.to_vec(),
            before: None,
        };
        files.before = files.listed();
        files
    }

    /// Each file the tests made, changed or deleted since, by its path from the directory with `/`
    /// between names, in order.
    pub fn written(&self) -> Vec<String> {
        let (Some(then), Some(now)) = (&self.before, self.listed()) else {
            return Vec::new();
        };
        let mut written: Vec<String> = now
            .iter()
            .filter(|(file, stamp)| then.get(*file) != Some(*stamp))
            .map(|(file, _)| file.clone())
            .chain(then.keys().filter(|file| !now.contains_key(*file)).cloned())
            .collect();
        written.sort();
        written
    }

    /// A clean copy of the directory, made in `into` (decision 79): every file the listing reads
    /// but those the tests made, changed or deleted since it was first listed. The files it left
    /// out, in order; none, with nothing copied, when none changed or the directory had too many
    /// files to list. A file that can't be copied is left out too: a test that needs it fails
    /// there, and so still fails on its own.
    pub fn copy_clean_to(&self, into: &Path) -> Option<Vec<String>> {
        let changed = self.written();
        if changed.is_empty() {
            return None;
        }
        let now = self.listed()?;
        for file in now.keys().filter(|file| !changed.contains(file)) {
            let from = self.directory.join(file);
            let to = into.join(file);
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = copy_as_it_is(&from, &to);
        }
        let _ = std::fs::create_dir_all(into);
        Some(changed)
    }

    /// Puts each file the tests made, changed or deleted back as it was, from `project`, the
    /// directory this one is a copy of: one the project has is written again, one it hasn't is
    /// removed. The files it put back, in order; none when none changed, or the directory had too
    /// many files to list. A test finds a file beside its source by its whole path, so a clean copy
    /// elsewhere is no help to it: a mutant that empties such a file fails it from then on.
    ///
    /// A file that differed from the project's before the tests ran, a source with the mutants in,
    /// is mutastic's own to write and stays as it is.
    pub fn put_back(&self, project: &Path) -> Vec<String> {
        let mut put_back = Vec::new();
        for file in self.written() {
            let here = self.directory.join(&file);
            let Some(then) = self.before.as_ref().and_then(|before| before.get(&file)) else {
                if std::fs::remove_file(&here).is_ok() {
                    put_back.push(file);
                }
                continue;
            };
            let theirs = project.join(&file);
            let same = std::fs::symlink_metadata(&theirs).is_ok_and(|meta| meta.len() == then.0);
            if same && replace(&theirs, &here, then.1).is_ok() {
                put_back.push(file);
            }
        }
        put_back
    }

    /// Every file in the directory and its stamp: none when there are more than [`MOST`].
    fn listed(&self) -> Option<BTreeMap<String, Stamp>> {
        let mut files = BTreeMap::new();
        let mut pending = vec![self.directory.clone()];
        while let Some(dir) = pending.pop() {
            // A directory deleted while the walk ran, or one it can't read: nothing to compare.
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    let name = entry.file_name();
                    let left_out =
                        LEFT_OUT.iter().any(|left| name == *left) || self.own.contains(&path);
                    if !left_out {
                        pending.push(path);
                    }
                    continue;
                }
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                let relative = path
                    .strip_prefix(&self.directory)
                    .unwrap_or(&path)
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                files.insert(relative, (meta.len(), meta.modified().ok()));
                if files.len() > MOST {
                    return None;
                }
            }
        }
        Some(files)
    }
}

/// `from` copied to `to`, a link as a link where links can be made.
fn copy_as_it_is(from: &Path, to: &Path) -> std::io::Result<()> {
    let kind = std::fs::symlink_metadata(from)?.file_type();
    if kind.is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(std::fs::read_link(from)?, to);
        #[cfg(not(unix))]
        return Err(std::io::Error::other("a link isn't copied here"));
    }
    std::fs::copy(from, to).map(|_| ())
}

/// `to` replaced by a copy of `from`, last changed at `changed`, as a listing found it.
fn replace(from: &Path, to: &Path, changed: Option<SystemTime>) -> std::io::Result<()> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)?;
    }
    if std::fs::symlink_metadata(to).is_ok() {
        std::fs::remove_file(to)?;
    }
    copy_as_it_is(from, to)?;
    let linked = std::fs::symlink_metadata(to)?.file_type().is_symlink();
    if let (Some(changed), false) = (changed, linked) {
        // Only so the file reads as unchanged from here on: one that can't be set is listed again.
        if let Ok(file) = std::fs::File::options().write(true).open(to) {
            let _ = file.set_modified(changed);
        }
    }
    Ok(())
}

/// `tests write execution_log.db in the working directory, so mutants ran one at a time`, naming
/// up to two files and how many more.
pub fn note(written: &[String]) -> String {
    format!(
        "tests write {} in the working directory, so mutants ran one at a time",
        named(written)
    )
}

/// `a`, `a and b`, or `a, b and 2 more`: up to two files, then how many more.
pub fn named(files: &[String]) -> String {
    match files {
        [one] => one.clone(),
        [one, two] => format!("{one} and {two}"),
        [one, two, rest @ ..] => format!("{one}, {two} and {} more", rest.len()),
        [] => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mutastic-working-files-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A file made, one changed and one deleted are each named, in order; one left alone isn't.
    #[test]
    fn a_file_made_changed_or_deleted_is_written() {
        let dir = dir("written");
        std::fs::write(dir.join("kept.txt"), "kept").unwrap();
        std::fs::write(dir.join("changed.db"), "a").unwrap();
        std::fs::write(dir.join("gone.log"), "gone").unwrap();
        let files = WorkingFiles::of(&dir, &[]);
        assert!(files.written().is_empty());
        std::fs::write(dir.join("changed.db"), "ab").unwrap();
        std::fs::remove_file(dir.join("gone.log")).unwrap();
        std::fs::create_dir_all(dir.join("data")).unwrap();
        std::fs::write(dir.join("data/new.db"), "new").unwrap();
        assert_eq!(files.written(), ["changed.db", "data/new.db", "gone.log"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// mutastic's own directory, version control's and a build's output aren't the tests' files.
    #[test]
    fn mutastics_own_version_controls_and_the_builds_are_left_out() {
        let dir = dir("left-out");
        let own = dir.join("work");
        for left in [
            own.join("x"),
            dir.join(".git/x"),
            dir.join("target/debug/x"),
        ] {
            std::fs::create_dir_all(left.parent().unwrap()).unwrap();
        }
        let files = WorkingFiles::of(&dir, std::slice::from_ref(&own));
        std::fs::write(own.join("log"), "w").unwrap();
        std::fs::write(dir.join(".git/index"), "i").unwrap();
        std::fs::write(dir.join("target/debug/out"), "o").unwrap();
        assert!(files.written().is_empty(), "{:?}", files.written());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A clean copy holds every file listed but those the tests made, changed or deleted, and
    /// says which it left out; with nothing changed there's none to make.
    #[test]
    fn a_clean_copy_leaves_out_what_the_tests_wrote() {
        let dir = dir("clean");
        let into = dir.join("work/clean");
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "kept").unwrap();
        std::fs::write(dir.join("changed.db"), "a").unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        let files = WorkingFiles::of(&dir, &[dir.join("work")]);
        assert_eq!(files.copy_clean_to(&into), None);
        assert!(!into.exists());
        std::fs::write(dir.join("changed.db"), "ab").unwrap();
        std::fs::write(dir.join("outbox.txt"), "hello").unwrap();
        std::fs::write(dir.join("target/out"), "o").unwrap();
        assert_eq!(
            files.copy_clean_to(&into),
            Some(vec!["changed.db".to_string(), "outbox.txt".to_string()])
        );
        assert_eq!(
            std::fs::read_to_string(into.join("src/lib.rs")).unwrap(),
            "kept"
        );
        for left in ["changed.db", "outbox.txt", "target", "work"] {
            assert!(!into.join(left).exists(), "{left}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A file the tests changed or deleted is the project's again, one they made is gone, and each
    /// reads as unchanged; a source that differed before they ran keeps what it holds.
    #[test]
    fn what_the_tests_wrote_is_put_back_from_the_project() {
        let project = dir("put-back-project");
        let copy = dir("put-back-copy");
        for at in [&project, &copy] {
            std::fs::create_dir_all(at.join("tests/data")).unwrap();
            std::fs::write(at.join("tests/data/words.txt"), "words").unwrap();
            std::fs::write(at.join("tests/data/gone.txt"), "gone").unwrap();
            std::fs::write(at.join("lib.rs"), "a > b").unwrap();
        }
        std::fs::write(copy.join("lib.rs"), "if live { a >= b } else { a > b }").unwrap();
        let files = WorkingFiles::of(&copy, &[]);
        assert!(files.put_back(&project).is_empty());
        std::fs::write(copy.join("tests/data/words.txt"), "").unwrap();
        std::fs::remove_dir_all(copy.join("tests/data")).unwrap();
        std::fs::create_dir_all(copy.join("tests/data")).unwrap();
        std::fs::write(copy.join("tests/data/words.txt"), "").unwrap();
        std::fs::write(copy.join("made.txt"), "made").unwrap();
        std::fs::write(copy.join("lib.rs"), "changed").unwrap();
        assert_eq!(
            files.put_back(&project),
            ["made.txt", "tests/data/gone.txt", "tests/data/words.txt"]
        );
        let read = |file: &str| std::fs::read_to_string(copy.join(file)).unwrap();
        assert_eq!(read("tests/data/words.txt"), "words");
        assert_eq!(read("tests/data/gone.txt"), "gone");
        assert_eq!(read("lib.rs"), "changed");
        assert!(!copy.join("made.txt").exists());
        assert_eq!(files.written(), ["lib.rs"]);
        for at in [&project, &copy] {
            let _ = std::fs::remove_dir_all(at);
        }
    }

    /// The note names up to two files and how many more.
    #[test]
    fn the_note_names_two_files_and_how_many_more() {
        let names = |n: usize| (1..=n).map(|i| format!("f{i}")).collect::<Vec<_>>();
        assert_eq!(
            note(&names(1)),
            "tests write f1 in the working directory, so mutants ran one at a time"
        );
        assert_eq!(
            note(&names(2)),
            "tests write f1 and f2 in the working directory, so mutants ran one at a time"
        );
        assert_eq!(
            note(&names(4)),
            "tests write f1, f2 and 2 more in the working directory, so mutants ran one at a time"
        );
    }
}
