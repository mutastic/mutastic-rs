//! The Rust edition's part of the core's model of a run ([`mutastic_core::edition::Extension`]):
//! how a test calls a function with whole numbers alone, the package as Cargo has it, and the
//! compiler, profile and unsafe code a run had. The core's `Function`, `Project` and `Report` keep
//! these in their `ext`.

use std::path::PathBuf;

use mutastic_core::edition::Extension;

use crate::rust_edition::Rust;
use crate::sites::callable::Callable;
use crate::sites::UnsafeMode;

impl Extension for Rust {
    type Function = Function;
    type Project = Package;
    type Run = Run;
}

/// What the Rust edition knows of a function with mutants in it.
#[derive(Clone, Debug, Default)]
pub struct Function {
    /// How a test calls it with whole numbers alone, when one can: what a suggested test writes.
    pub callable: Option<Callable>,
    /// Its parameters that are its inputs, as a card's fix may name them (decision 78).
    pub inputs: Vec<String>,
}

/// The package under test, as Cargo has it.
#[derive(Clone, Debug)]
pub struct Package {
    /// The package's version, `1.0.19`: with its directory, what names it to Cargo past doubt.
    pub version: String,
    /// Every target of the package, whose tests a run may list: its name, whether it's the
    /// library, and its crate root, relative to the workspace (`pricing`, false,
    /// `tests/pricing.rs`).
    pub targets: Vec<crate::workspace::Target>,
    /// The package's library's crate name (`semver`), or its first binary's.
    pub crate_name: String,
    /// The package's Rust edition, `2021`.
    pub edition: String,
    /// The features the build turns on: the default ones and what they enable, or as the arguments
    /// given to Cargo choose (`build_args::features`).
    pub features: std::collections::BTreeSet<String>,
    /// The directories of the workspace's packages, relative to the workspace.
    pub members: std::collections::BTreeSet<PathBuf>,
    /// The property-testing frameworks the package depends on.
    pub properties: std::collections::BTreeSet<crate::properties::Framework>,
    /// The `CARGO_PKG_*` variables cargo sets when it runs one of the package's test binaries
    /// ([`crate::cargo_env`]).
    pub cargo_env: Vec<(String, String)>,
}

/// What the Rust edition knows of a run.
#[derive(Clone, Debug)]
pub struct Run {
    /// The compiler's version, as `rustc --version` says it.
    pub rustc: String,
    /// The settings the user's crate was built with, from Cargo: `opt_level`, `debug_assertions`,
    /// `overflow_checks`.
    pub profile: serde_json::Value,
    /// How much of the code in and around `unsafe` got mutants.
    pub unsafe_mode: UnsafeMode,
}
