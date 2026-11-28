//! The project under test, as every edition has it: where it is, where its build goes, and
//! mutastic's folders there. What an edition knows of it besides is its own
//! ([`Extension::Project`]).

use std::path::PathBuf;

use crate::edition::Extension;

/// The project under test.
#[derive(Clone, Debug)]
pub struct Project<X: Extension = ()> {
    /// The directory mutastic was pointed at, as given, for the commands it prints.
    pub given: String,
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

    pub fn copy_dir(&self) -> PathBuf {
        self.mutastic_dir().join("copy")
    }

    pub fn build_dir(&self) -> PathBuf {
        self.mutastic_dir().join("target")
    }
}
