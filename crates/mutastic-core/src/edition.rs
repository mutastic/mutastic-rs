//! What an edition gives the core: its own words, where the core's shared behaviour needs a
//! language's. The Rust edition's are `mutastic`'s `rust_edition::Rust`.

/// An edition's own words, as the core's modules take them.
pub trait Edition {
    /// Its name, as `--edition` takes it and as its mutants' ids are made with: `rust`.
    const NAME: &'static str;
    /// Where a bug in it is reported: `https://github.com/mutastic/mutastic-rs/issues`.
    const ISSUES: &'static str;
    /// The tools a command an error ends in runs, each as a command line starts with it:
    /// `mutastic `, `git `, and its build tool's.
    const TOOLS: &'static [&'static str];
    /// Its source files, as git's pathspecs: what `--since` reads the changed lines of.
    const SOURCES: &'static [&'static str];
    /// What separates a module from what's in it, in a function's path: Rust's `::`.
    const PATH_SEPARATOR: &'static str;
    /// The steps a build of every mutant takes, as the summary's `Build` row names them: Cargo's
    /// `check` and `build`.
    const BUILD_STEPS: &'static [&'static str];
}

/// What an edition knows besides the core's model of a run, as types of its own: of a function
/// with mutants in it, of the project and of a run. The core's
/// [`Function`](crate::sites::Function), [`Project`](crate::project::Project) and
/// [`Report`](crate::run::Report) keep the edition's in their `ext`. An edition with nothing to
/// add gives `()`, as the core's own tests do.
pub trait Extension {
    /// Of a function: the Rust edition's, how a test calls it with whole numbers alone.
    type Function: Clone + std::fmt::Debug + Send + Sync;
    /// Of the project: the Rust edition's, the package as Cargo has it.
    type Project: Clone + std::fmt::Debug + Send + Sync;
    /// Of a run: the Rust edition's, the compiler's version, the build's profile and how much
    /// unsafe code it mutated.
    type Run: Clone + std::fmt::Debug + Send + Sync;
}

impl Extension for () {
    type Function = ();
    type Project = ();
    type Run = ();
}
