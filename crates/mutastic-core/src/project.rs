//! The project under test, as every edition has it: where it is, where its build goes, and
//! mutastic's folders there. What an edition knows of it besides is its own
//! ([`Extension::Project`]).

use std::path::{Path, PathBuf};

use crate::edition::Extension;

/// The project under test.
#[derive(Clone, Debug)]
pub struct Project<X: Extension = ()> {
    /// The directory mutastic was pointed at, as given, for the commands it prints.
    pub given: String,
    /// The workspace's directory: the package's and its roots are relative to it.
    pub workspace: PathBuf,
    /// Where the build's output goes: mutastic's own folder is in it.
    pub target: PathBuf,
    /// The package, as its build tool names it.
    pub package: String,
    /// The package's directory, relative to the workspace.
    pub package_dir: PathBuf,
    /// Where its source is found from, relative to the workspace: the Rust edition's, the crate
    /// roots of the package's library and binaries.
    pub roots: Vec<PathBuf>,
    /// What the edition knows of the project besides: the Rust edition's, the package as Cargo
    /// has it.
    pub ext: X::Project,
}

impl<X: Extension> Project<X> {
    /// mutastic's folder in the build's output.
    pub fn mutastic_dir(&self) -> PathBuf {
        self.target.join("mutastic")
    }

    /// Where the workspace is copied for the mutants to be built in.
    pub fn copy_dir(&self) -> PathBuf {
        self.mutastic_dir().join("copy")
    }

    /// Where the copy's build output goes.
    pub fn build_dir(&self) -> PathBuf {
        self.mutastic_dir().join("target")
    }
}

/// A relative path as mutastic shows it and keys it, `src/lib.rs`, with `/` between its parts on
/// every platform: cards, places and reports read the same on Windows as elsewhere, and Windows
/// takes `/` in a path as it takes `\\`. Elsewhere `\\` can be part of a name, so it's left as it is.
pub fn slashed(path: &Path) -> String {
    let text = path.display().to_string();
    if cfg!(windows) {
        text.replace('\\', "/")
    } else {
        text
    }
}

/// `target/mutastic/mutation.json`, from `given`, or the whole path when it's outside.
pub fn shown(given: &Path, file: &Path) -> String {
    // As given first: on Windows a path that isn't there yet can't be made real, and the real
    // directory it's in is a `\\?\` path it would never match.
    if let Ok(inside) = file.strip_prefix(given) {
        return slashed(inside);
    }
    let real = |path: &Path| std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    match real(file).strip_prefix(real(given)) {
        Ok(inside) => slashed(inside),
        Err(_) => file.display().to_string(),
    }
}
