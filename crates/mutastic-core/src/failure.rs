//! Why mutastic couldn't run, for a tool or an agent: the `run-failed` event, the last on stdout in
//! the agent and jsonl formats, with the same words stderr has. Its `code` names the kind of
//! failure, stable from release to release, and is the anchor of its entry in
//! `docs/reference/errors.md`; each command the error ends in is in `help`, with whether it can be
//! run as it is. Codes never appear in the text a person reads. The shape is the family's
//! (`tastic_cli::failure`); the codes, a closed list, are mutastic's.

pub use tastic_cli::failure::{applicability, help_among};

/// The kind of failure, set where the error is raised (decision 13): an error can't reach a person
/// without one, and nothing works it out from the words afterwards, so rewording a message never
/// moves its code. Each of [`Code::ALL`] has an entry on the Rust edition's errors page, and the
/// docs test holds the two to each other; [`Code::XCODE`]'s are the Swift edition's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// The directory named isn't there.
    NoDirectory,
    /// No project in the directory or any directory above it.
    NoProject,
    /// A workspace's root, or a directory in a workspace but in none of its packages.
    WorkspaceRoot,
    /// There's no `cargo` to run.
    NoCargo,
    /// A command mutastic doesn't have, or `gate` without open, check or close.
    UnknownCommand,
    /// An option mutastic doesn't have.
    UnknownOption,
    /// A value an option doesn't take, or none where it needs one.
    OptionValue,
    /// An option mutastic has, on a command that doesn't take it.
    OptionNotTaken,
    /// A word the command doesn't take, after its directory.
    ExtraWords,
    /// A command that needs a mutant's id given something else, or `ignore` without its reason.
    NeedsId,
    /// An id that's a mutant's shape, but no mutant of the package.
    UnknownId,
    /// `--at` asked for lines with no mutant on them.
    NoMutantAt,
    /// `--at` named a file that isn't one of the package's sources.
    OutsideSources,
    /// A `mutastic.yaml`, a rules file, or `.mutastic/ignores.yaml` that mutastic can't read.
    Config,
    /// A `MUTASTIC_` variable set to a value it doesn't take.
    Environment,
    /// `--fail-on-new` with no `.mutastic/baseline.yaml` to tell new misses from.
    NoBaseline,
    /// Git couldn't say what changed: no git, no repository or commit, or an unknown commit.
    Git,
    /// Shares `--from-shards` can't put together as one run.
    Shards,
    /// A directory where either edition could run: say which with `--edition`.
    BothEditions,
    /// The package doesn't build before any mutant is in it.
    BuildFailed,
    /// The package builds, but mutastic's copy of it, with the mutants in, doesn't.
    CopyBuildFailed,
    /// A test fails with no mutant in, every time it runs.
    RedBaseline,
    /// A test ended its test process with no mutant in: an exit its code called, or a crash.
    TestsStopped,
    /// A test ran past the coverage pass's limit with no mutant in.
    TestsTimedOut,
    /// The package has tests, and none of them runs.
    NoTests,
    /// The tests ran and passed, and reached none of the code with mutants.
    NothingCovered,
    /// The Java edition can't run.
    JavaEdition,
    /// A Swift project, which the Swift edition reads once it's released.
    SwiftEdition,
    /// A proc-macro crate, which mutastic can't mutate yet.
    ProcMacro,
    /// A file mutastic reads or writes couldn't be: a full disk, a directory that isn't writable, a
    /// file where it keeps a directory.
    Disk,
    /// Anything else: an error mutastic has no entry for yet.
    Other,
    /// A bug in mutastic itself: it panicked.
    Internal,
    /// An Xcode project has more than one scheme that tests, and the run names none of them.
    SchemeAmbiguous,
    /// The Xcode installed, or the one `xcode-select` picks, is older than the Swift edition takes.
    XcodeTooOld,
    /// The test runner, `xcodebuild` or `swift test`, failed itself, not a test in it.
    RunnerFailed,
    /// The package's dependencies couldn't be resolved.
    ResolveFailed,
    /// A module that builds only for Apple platforms, run on Linux.
    AppleOnlyOnLinux,
    /// No build tool the edition can use: none on the `PATH`, or one older than it takes. The
    /// contract's generic name; the Rust edition's own is [`Code::NoCargo`].
    NoBuildTool,
}

impl Code {
    /// Every code, in the errors page's order.
    pub const ALL: &[Code] = &[
        Code::NoDirectory,
        Code::NoProject,
        Code::WorkspaceRoot,
        Code::NoCargo,
        Code::UnknownCommand,
        Code::UnknownOption,
        Code::OptionValue,
        Code::OptionNotTaken,
        Code::ExtraWords,
        Code::NeedsId,
        Code::UnknownId,
        Code::NoMutantAt,
        Code::OutsideSources,
        Code::Config,
        Code::Environment,
        Code::NoBaseline,
        Code::Git,
        Code::Shards,
        Code::BothEditions,
        Code::BuildFailed,
        Code::CopyBuildFailed,
        Code::RedBaseline,
        Code::TestsStopped,
        Code::TestsTimedOut,
        Code::NoTests,
        Code::NothingCovered,
        Code::JavaEdition,
        Code::SwiftEdition,
        Code::ProcMacro,
        Code::Disk,
        Code::Other,
        Code::Internal,
    ];

    /// The Swift edition's own codes for Xcode projects, the contract's difference N31: the Rust
    /// edition never raises them, so they aren't in [`Code::ALL`] or on its errors page.
    pub const XCODE: &[Code] = &[
        Code::SchemeAmbiguous,
        Code::XcodeTooOld,
        Code::RunnerFailed,
        Code::ResolveFailed,
        Code::AppleOnlyOnLinux,
    ];

    /// The contract's codes the Rust edition names otherwise (decision 12), as the other editions
    /// raise them: `no-build-tool`, which is Rust's `no-cargo`. Not in [`Code::ALL`] or on the Rust
    /// edition's errors page.
    pub const SHARED: &[Code] = &[Code::NoBuildTool];

    /// The code `name` names, of every code mutastic has: those of the family's command line among
    /// them.
    pub fn named(name: &str) -> Option<Code> {
        Code::ALL
            .iter()
            .chain(Code::XCODE)
            .chain(Code::SHARED)
            .copied()
            .find(|code| code.name() == name)
    }

    /// As the event and the errors page write it: `no-directory`.
    pub fn name(self) -> &'static str {
        match self {
            Code::NoDirectory => "no-directory",
            Code::NoProject => "no-project",
            Code::WorkspaceRoot => "workspace-root",
            Code::NoCargo => "no-cargo",
            Code::UnknownCommand => "unknown-command",
            Code::UnknownOption => "unknown-option",
            Code::OptionValue => "option-value",
            Code::OptionNotTaken => "option-not-taken",
            Code::ExtraWords => "extra-words",
            Code::NeedsId => "needs-id",
            Code::UnknownId => "unknown-id",
            Code::NoMutantAt => "no-mutant-at",
            Code::OutsideSources => "outside-sources",
            Code::Config => "config",
            Code::Environment => "environment",
            Code::NoBaseline => "no-baseline",
            Code::Git => "git",
            Code::Shards => "shards",
            Code::BothEditions => "both-editions",
            Code::BuildFailed => "build-failed",
            Code::CopyBuildFailed => "copy-build-failed",
            Code::RedBaseline => "red-baseline",
            Code::TestsStopped => "tests-stopped",
            Code::TestsTimedOut => "tests-timed-out",
            Code::NoTests => "no-tests",
            Code::NothingCovered => "nothing-covered",
            Code::JavaEdition => "java-edition",
            Code::SwiftEdition => "swift-edition",
            Code::ProcMacro => "proc-macro",
            Code::Disk => "disk",
            Code::Other => "other",
            Code::Internal => "internal",
            Code::SchemeAmbiguous => "scheme-ambiguous",
            Code::XcodeTooOld => "xcode-too-old",
            Code::RunnerFailed => "runner-failed",
            Code::ResolveFailed => "resolve-failed",
            Code::AppleOnlyOnLinux => "apple-only-on-linux",
            Code::NoBuildTool => "no-build-tool",
        }
    }

    /// The status a failure with this code exits with, by the Rust edition's rule (the contract's
    /// difference N34): 3 when the tests fail without any mutant, `red-baseline`, and 2 for every
    /// other, a runner's or mutastic's own failure too.
    pub fn exit(self) -> u8 {
        if self == Code::RedBaseline {
            crate::command::TESTS_FAIL
        } else {
            2
        }
    }

    /// The failure this code names, in `message`'s words.
    pub fn with(self, message: impl Into<String>) -> Failure {
        Failure {
            code: self,
            message: message.into(),
            correction: None,
            needs_git: None,
        }
    }
}

/// Why mutastic couldn't run: the kind of failure, and what a person reads after `mutastic: `.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// The kind of failure.
    pub code: Code,
    /// What a person reads after `mutastic: `.
    pub message: String,
    /// A word of the command line, and the close name to write in its place: the line, so
    /// corrected, follows the message, once the line is known.
    pub correction: Option<(String, String)>,
    /// What asked git where a change starts, when git couldn't say: the command that runs without
    /// git follows the message, once the line is known.
    pub needs_git: Option<NeedsGit>,
}

/// What needs git to say where a change starts: `--since`, or the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NeedsGit {
    /// `--since` asked.
    Since,
    /// The gate, which starts a task from a git commit.
    Gate,
}

impl NeedsGit {
    /// What asks git, and why, as a message about git missing starts.
    pub fn asking(self) -> &'static str {
        match self {
            NeedsGit::Since => "--since asks git what changed",
            NeedsGit::Gate => "the gate starts a task from a git commit",
        }
    }

    /// The command that runs without git, from `args`, the line as typed: the same without
    /// `--since`, or `run` on the directory typed in place of the gate.
    fn instead(self, args: &[String]) -> String {
        let (without, words): (&str, Vec<String>) = match self {
            NeedsGit::Since => (
                "--since",
                args.iter()
                    .filter(|arg| *arg != "--since" && !arg.starts_with("--since="))
                    .map(|arg| crate::command_line::shell(arg))
                    .collect(),
            ),
            NeedsGit::Gate => (
                "the gate",
                std::iter::once("run".to_string())
                    .chain(
                        args.iter()
                            .skip(2)
                            .filter(|arg| !arg.starts_with('-'))
                            .map(|arg| crate::command_line::shell(arg)),
                    )
                    .collect(),
            ),
        };
        format!(
            "Or to test all the code without {without}:\n  mutastic {}",
            words.join(" ")
        )
    }
}

impl Failure {
    /// The failure, with `typed`, a word of the command line or part of one, to be corrected to
    /// `instead` in the line that follows it.
    pub fn correcting(mut self, typed: &str, instead: &str) -> Failure {
        self.correction = Some((typed.to_string(), instead.to_string()));
        self
    }

    /// The failure, from git's not saying where a change starts for `needs`, with the command
    /// that runs without git to follow it.
    pub fn needing_git(mut self, needs: NeedsGit) -> Failure {
        self.needs_git = Some(needs);
        self
    }

    /// The failure with its correction made in `args`, the line as typed, as the line to copy that
    /// ends its message; as it was when the word isn't in the line.
    pub fn corrected(mut self, args: &[String]) -> Failure {
        if let Some(needs) = self.needs_git.take() {
            self.message = format!("{}\n{}", self.message, needs.instead(args));
        }
        if let Some((typed, instead)) = self.correction.take() {
            if let Some(line) =
                tastic_cli::failure::corrected_line("mutastic", args, &typed, &instead)
            {
                self.message = format!("{}\n{line}", self.message);
            }
        }
        self
    }
}

/// A failure the family's command line raised, by its code's name, which is one of mutastic's.
impl From<tastic_cli::failure::Failure> for Failure {
    fn from(failure: tastic_cli::failure::Failure) -> Failure {
        Failure {
            code: Code::named(failure.code).unwrap_or(Code::Other),
            message: failure.message,
            correction: failure.correction,
            needs_git: None,
        }
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// A file mutastic reads or writes couldn't be, in `said`'s words, which name the file and give the
/// system's reason: `couldn't make target/mutastic: Not a directory (os error 20)`. As the Java
/// edition's `Disk`, what to do about the commonest reasons follows: they're the machine's, not the
/// run's.
pub fn disk(said: impl Into<String>) -> Failure {
    let said = said.into();
    let advice = disk_advice(&said);
    Code::Disk.with(format!("{said}{advice}"))
}

/// What to do about a full disk, a place that can't be written to, or a file where a directory
/// goes, by the system's words for each, on Unix and on Windows; nothing for any other reason.
fn disk_advice(reason: &str) -> &'static str {
    let reason = reason.to_lowercase();
    let says = |any: &[&str]| any.iter().any(|words| reason.contains(words));
    if says(&["no space left", "not enough space"]) {
        ". The disk is full: free some space, and run mutastic again"
    } else if says(&[
        "permission denied",
        "read-only file system",
        "access is denied",
    ]) {
        ". mutastic keeps its work in the package's target directory, and its decisions in \
         .mutastic: both need to be writable"
    } else if says(&["not a directory", "file exists", "already exists"]) {
        ". A file is where mutastic keeps a directory: move it, and run mutastic again"
    } else {
        ""
    }
}

/// The failure a panic is: a bug in mutastic, with where it panicked and where to report it, the
/// edition's issues (`https://github.com/mutastic/mutastic-rs/issues`).
pub fn internal_at(panic: &std::panic::PanicHookInfo<'_>, issues: &str) -> Failure {
    let (said, place) = tastic_cli::failure::panicked(panic);
    Code::Internal.with(internal_message(&said, &place, issues))
}

fn internal_message(said: &str, place: &str, issues: &str) -> String {
    tastic_cli::failure::internal_message("mutastic", said, place, issues)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An edition's tools, as the help reads them.
    const TOOLS: &[&str] = &["mutastic ", "cargo ", "git "];

    #[test]
    fn a_panic_is_said_as_a_bug_with_where_to_report_it() {
        let said = internal_message("index out of bounds", ", at src/engine.rs:12", "issues");
        assert!(said.starts_with(
            "internal error: index out of bounds, at src/engine.rs:12. That's a bug in mutastic"
        ));
        assert!(said.ends_with("with the error above:\n  issues"));
    }

    #[test]
    fn a_file_failure_is_the_disks_with_what_to_do_about_it() {
        let full =
            disk("couldn't write target/mutastic/tests.log: No space left on device (os error 28)");
        assert_eq!(full.code, Code::Disk);
        assert_eq!(
            full.message,
            "couldn't write target/mutastic/tests.log: No space left on device (os error 28). The \
             disk is full: free some space, and run mutastic again"
        );
        assert!(disk("couldn't make target/mutastic: Permission denied (os error 13)")
            .message
            .ends_with(". mutastic keeps its work in the package's target directory, and its decisions in .mutastic: both need to be writable"));
        assert!(
            disk("couldn't make target/mutastic: Not a directory (os error 20)")
                .message
                .ends_with(
                    ". A file is where mutastic keeps a directory: move it, and run mutastic again"
                )
        );
        let other = disk("couldn't read shares: Input/output error (os error 5)");
        assert_eq!(
            other.message,
            "couldn't read shares: Input/output error (os error 5)"
        );
    }

    #[test]
    fn each_code_has_a_name_of_its_own() {
        let mut names: Vec<&str> = Code::ALL
            .iter()
            .chain(Code::XCODE)
            .chain(Code::SHARED)
            .map(|code| code.name())
            .collect();
        let all = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), all);
    }

    #[test]
    fn each_code_the_command_line_raises_is_one_of_mutastics() {
        for name in tastic_cli::failure::RAISED {
            let code = Code::named(name).map(Code::name);
            assert_eq!(code, Some(*name));
            assert!(Code::ALL.iter().any(|code| code.name() == *name), "{name}");
        }
        let raised = tastic_cli::failure::Failure::new("option-value", "--x takes no value")
            .correcting("x", "y");
        let failure = Failure::from(raised);
        assert_eq!(failure.code, Code::OptionValue);
        assert_eq!(failure.message, "--x takes no value");
        assert_eq!(failure.correction, Some(("x".to_string(), "y".to_string())));
    }

    #[test]
    fn the_shared_codes_are_the_contracts_generic_names_and_exit_2() {
        let given: Vec<(&str, u8)> = Code::SHARED
            .iter()
            .map(|code| (code.name(), code.exit()))
            .collect();
        assert_eq!(given, [("no-build-tool", 2)]);
    }

    #[test]
    fn the_xcode_codes_are_refusals_that_exit_2() {
        let given: Vec<(&str, u8)> = Code::XCODE
            .iter()
            .map(|code| (code.name(), code.exit()))
            .collect();
        assert_eq!(
            given,
            [
                ("scheme-ambiguous", 2),
                ("xcode-too-old", 2),
                ("runner-failed", 2),
                ("resolve-failed", 2),
                ("apple-only-on-linux", 2),
            ]
        );
        assert!(Code::XCODE.iter().all(|code| !Code::ALL.contains(code)));
    }

    #[test]
    fn only_the_tests_failing_without_any_mutant_exit_3() {
        for code in Code::ALL {
            let exit = if *code == Code::RedBaseline { 3 } else { 2 };
            assert_eq!(code.exit(), exit, "{}", code.name());
        }
    }

    #[test]
    fn each_command_says_whether_it_runs_as_it_is() {
        let placeholder = "there's no project here for mutastic to test.\nGo to your project:\n  mutastic run <project directory>";
        assert_eq!(
            help_among(placeholder, TOOLS),
            ["mutastic run <project directory>"]
        );
        assert_eq!(
            applicability("mutastic run <project directory>", placeholder),
            "placeholders"
        );
        let red = "t fails without any mutant, so mutastic can't judge one.\nIts output is in x. To run it alone:\n  cargo test -p red --lib -- --exact t";
        assert_eq!(
            help_among(red, TOOLS),
            ["cargo test -p red --lib -- --exact t"]
        );
        assert_eq!(applicability(&help_among(red, TOOLS)[0], red), "exact");
        let near = "m1 isn't a mutant of p. There's one called m2. To see its mutants:\n  mutastic mutants .";
        assert_eq!(applicability("mutastic mutants .", near), "exact");
        assert_eq!(applicability("mutastic verify m2 .", near), "maybe");
        let package = "there's no directory shpo.\nThere's a package called shop, in crates/shop. To test it:\n  mutastic run crates/shop";
        assert_eq!(applicability("mutastic run crates/shop", package), "maybe");
    }
}
