//! A directory only this person can open, for what mutastic writes in the system's temporary one.
//! That one is everyone's on a shared machine: a file there under a name another account can guess
//! is one it can make first, and a project's source there is one it can read.

use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// How many names are tried before giving up: one that's taken is never used.
const NAMES: usize = 16;

/// Makes the directory `path`, readable and writable by this person alone. It fails when anything
/// is there already, a link included, so what's in it is only what this process puts there.
pub fn create(path: &Path) -> std::io::Result<()> {
    #[cfg_attr(not(unix), expect(unused_mut, reason = "only Unix has a mode to set"))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

/// A new directory of its own, deleted with what's in it when it's dropped.
#[derive(Debug)]
pub struct Private(PathBuf);

impl Private {
    /// A new directory in the system's temporary one, its name beginning with `name`.
    pub fn new(name: &str) -> std::io::Result<Private> {
        let parent = std::env::temp_dir();
        Private::first((0..NAMES).map(|_| parent.join(format!("{name}-{}", unguessed()))))
    }

    /// The first of `paths` that isn't taken, made.
    fn first(paths: impl Iterator<Item = PathBuf>) -> std::io::Result<Private> {
        for path in paths {
            match create(&path) {
                Ok(()) => return Ok(Private(path)),
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(ErrorKind::AlreadyExists.into())
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// 16 hex digits another account can't guess: std's hasher keys are random.
fn unguessed() -> String {
    use std::hash::{BuildHasher as _, Hasher as _};
    let drawn = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    format!("{drawn:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_thats_taken_is_never_used() {
        let parent = Private::new("mutastic-private").unwrap();
        let (taken, free) = (parent.path().join("taken"), parent.path().join("free"));
        std::fs::create_dir(&taken).unwrap();
        std::fs::write(taken.join("theirs"), "").unwrap();
        let made = Private::first([taken.clone(), free.clone()].into_iter()).unwrap();
        assert_eq!(made.path(), free);
        let refused = Private::first([taken.clone()].into_iter()).unwrap_err();
        assert_eq!(refused.kind(), ErrorKind::AlreadyExists);
        assert!(taken.join("theirs").is_file());
        let nowhere = parent.path().join("nowhere").join("a");
        let missing = Private::first([nowhere].into_iter()).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
    }

    #[test]
    fn it_goes_with_what_is_in_it_and_no_two_are_one() {
        let one = Private::new("mutastic-private").unwrap();
        let other = Private::new("mutastic-private").unwrap();
        assert_ne!(one.path(), other.path());
        std::fs::write(one.path().join("index"), "").unwrap();
        let path = one.path().to_path_buf();
        drop(one);
        assert!(!path.exists());
        assert!(other.path().is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn only_this_person_can_open_it_and_a_link_is_never_followed() {
        use std::os::unix::fs::PermissionsExt as _;
        let parent = Private::new("mutastic-private").unwrap();
        let mode = std::fs::metadata(parent.path())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
        let (theirs, link) = (parent.path().join("theirs"), parent.path().join("link"));
        std::fs::create_dir(&theirs).unwrap();
        std::os::unix::fs::symlink(&theirs, &link).unwrap();
        assert_eq!(create(&link).unwrap_err().kind(), ErrorKind::AlreadyExists);
    }
}
