//! The gate's count of the tests a task starts with, made in the background, as `mutastic-core`'s
//! [`gate_count`](mutastic_core::gate_count) makes it for every edition, with the Rust edition's
//! package, read by `cargo metadata`, and its tests, listed from the binaries its copy builds, with
//! the build's arguments the gate's run was given.

use std::path::Path;

use mutastic_core::gate_count::Counting;

use crate::failure::Failure;
use crate::rust_edition::Rust;
use crate::testrun::Names;
use crate::workspace::{self, Project};

pub use mutastic_core::gate_count::{active, stop, wait, MARKER};

impl Counting for Rust {
    fn environment() -> Vec<(&'static str, String)> {
        vec![(crate::build_args::FOR_COUNT, crate::build_args::for_count())]
    }

    fn in_count() {
        crate::build_args::from_gate();
    }

    fn read(dir: &str) -> Result<Project, Failure> {
        workspace::read(dir)
    }

    fn listed(project: &Project) -> Result<Names, Failure> {
        crate::gate::listed(project)
    }
}

/// Starts the count of the tests in `tree`, the working tree of `dir` as `gate open` found it, and
/// returns its token at once; empty when it couldn't start.
pub fn start(dir: &Path, work: &Path, tree: &str) -> String {
    mutastic_core::gate_count::start::<Rust>(dir, work, tree)
}

/// The count itself: `args` are the binary, the package's directory and the tree.
pub fn run(args: &[std::ffi::OsString]) -> std::process::ExitCode {
    mutastic_core::gate_count::run::<Rust>(args)
}
