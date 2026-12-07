//! mutastic as Cargo's `RUSTC_WORKSPACE_WRAPPER`: Cargo runs `mutastic <rustc> <args>` for the
//! copy's own crates only, so a flag added here never reaches a dependency, and the project's own
//! rustflags still apply.

#![expect(clippy::disallowed_methods, reason = "runs rustc as Cargo's wrapper")]

use std::ffi::OsString;
use std::process::{Command, ExitCode};

/// Set in the environment of the builds mutastic runs, so the binary knows it's the wrapper.
pub const MARKER: &str = "MUTASTIC_RUSTC_WRAPPER";

/// Whether this process is the wrapper.
pub fn active(args: &[OsString]) -> bool {
    std::env::var_os(MARKER).is_some() && args.len() >= 2
}

/// The `cfg` the copy's switches read before `main` under: only mutastic's own builds of the copy
/// have it. A build a test runs itself (a `cargo build` of a fixture that depends on the crate by
/// path) compiles the copy without the wrapper, so with the project's own lints, and there the
/// switches hold nothing `forbid(unsafe_code)` refuses: they read on first use instead.
pub const EAGER: &str = "mutastic_eager";

/// Runs rustc with the copy's flags: lints capped, so a `deny(warnings)` in the project doesn't
/// fail a build whose rewritten code it was never meant to judge, and the switches read before
/// `main` ([`EAGER`]). For the package under test, it first keeps the `cfg`s the compile has, as
/// the build's own word on what code it has.
pub fn run(args: &[OsString]) -> ExitCode {
    crate::cfg::record(&args[1..]);
    let mut command = Command::new(&args[1]);
    command.args(&args[2..]).env_remove(MARKER);
    if args.iter().any(|arg| arg == "--crate-name") {
        command.args(["--cap-lints=allow", "--cfg", EAGER]);
    }
    match command.status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(1).clamp(0, 255) as u8),
        Err(error) => {
            stderr_line!(
                "mutastic: couldn't run {}: {error}",
                args[1].to_string_lossy()
            );
            ExitCode::FAILURE
        }
    }
}
