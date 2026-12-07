//! The user's coverage instrumentation, which mutastic's builds and test runs leave out. In a shell
//! `cargo llvm-cov show-env` set up, the build runs through cargo-llvm-cov as `RUSTC_WRAPPER`,
//! which adds `-C instrument-coverage`, and every instrumented process writes a profile to
//! `LLVM_PROFILE_FILE`, in the user's `target/`. mutastic records what each test reaches itself,
//! with the switches in its copy, so its copy built instrumented is slower for nothing, and each
//! test process it starts, hundreds in a run, would leave a profile beside the user's own.
//!
//! So mutastic's builds and test processes get the environment without it: cargo-llvm-cov's
//! wrapper (the user's own wrapper from before it, if it kept one), its `CARGO_LLVM_COV*` and
//! `__CARGO_LLVM_COV*` variables, `LLVM_PROFILE_FILE`, and, in rustflags that instrument, the flags
//! that do and the `cfg`s cargo-llvm-cov adds with them, as `cargo llvm-cov --no-rustc-wrapper`
//! and older releases set them.

#![expect(
    clippy::disallowed_methods,
    reason = "the coverage tools' variables in the environment mutastic's builds would inherit"
)]

use std::process::Command;

/// Set to `1` while cargo-llvm-cov is the `RUSTC_WRAPPER`.
const LLVM_COV_WRAPPER: &str = "__CARGO_LLVM_COV_RUSTC_WRAPPER";
/// The wrapper the user had before cargo-llvm-cov's, which it runs in turn.
const LLVM_COV_PRE_EXISTING: &str = "__CARGO_LLVM_COV_RUSTC_WRAPPER_PRE_EXISTING";

/// Leaves the instrumentation out of a build or test process mutastic starts.
pub fn leave_out(command: &mut Command) {
    for (name, value) in changes(&inherited()) {
        match value {
            Some(value) => command.env(name, value),
            None => command.env_remove(name),
        };
    }
}

/// A variable as mutastic's builds see it, with the instrumentation left out.
pub fn var(name: &str) -> Option<String> {
    match changes(&inherited())
        .into_iter()
        .find(|(changed, _)| changed == name)
    {
        Some((_, value)) => value,
        None => std::env::var(name).ok(),
    }
}

/// The environment a process mutastic starts inherits, the variables that are text.
fn inherited() -> Vec<(String, String)> {
    std::env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

/// What changes in `environment` for mutastic's builds and test runs: each variable, with its new
/// value, or `None` to remove it. Nothing when nothing instruments.
pub fn changes(environment: &[(String, String)]) -> Vec<(String, Option<String>)> {
    let get = |name: &str| {
        environment
            .iter()
            .find(|(set, _)| set == name)
            .map(|(_, value)| value.clone())
    };
    let mut changed = Vec::new();
    if get(LLVM_COV_WRAPPER).is_some() {
        changed.push(("RUSTC_WRAPPER".to_string(), get(LLVM_COV_PRE_EXISTING)));
    }
    for (name, value) in environment {
        let tools = name.starts_with("CARGO_LLVM_COV")
            || name.starts_with("__CARGO_LLVM_COV")
            || name == "LLVM_PROFILE_FILE";
        if tools {
            changed.push((name.clone(), None));
        } else if let Some(separator) = flags_separator(name) {
            let flags: Vec<&str> = value
                .split(separator)
                .filter(|flag| !flag.is_empty())
                .collect();
            if let Some(kept) = uninstrumented(&flags) {
                changed.push((name.clone(), Some(kept.join(&separator.to_string()))));
            }
        }
    }
    changed
}

/// How a variable of rustc's flags separates them: `RUSTFLAGS` and a target's by spaces, the
/// encoded ones by `\x1f`. `None` for any other variable.
fn flags_separator(name: &str) -> Option<char> {
    let target_flags = name.starts_with("CARGO_TARGET_") && name.ends_with("_RUSTFLAGS");
    if name == "RUSTFLAGS" || name == "RUSTDOCFLAGS" || target_flags {
        Some(' ')
    } else if name == "CARGO_ENCODED_RUSTFLAGS" || name == "CARGO_ENCODED_RUSTDOCFLAGS" {
        Some('\x1f')
    } else {
        None
    }
}

/// `flags` without the coverage instrumentation, when they have it: `-C instrument-coverage` in
/// any spelling, and the `cfg`s and options cargo-llvm-cov adds with it. `None` when they don't
/// instrument, so a `--cfg=coverage` of the user's own stays.
fn uninstrumented<'a>(flags: &[&'a str]) -> Option<Vec<&'a str>> {
    let mut units: Vec<(String, Vec<&'a str>)> = Vec::new();
    let mut at = 0;
    while at < flags.len() {
        let flag = flags[at];
        let takes_next = matches!(flag, "-C" | "-Z" | "--cfg") && at + 1 < flags.len();
        let unit = if takes_next {
            at += 1;
            let joined = if flag == "--cfg" {
                format!("--cfg={}", flags[at])
            } else {
                format!("{flag}{}", flags[at])
            };
            (joined, vec![flag, flags[at]])
        } else {
            (flag.to_string(), vec![flag])
        };
        units.push(unit);
        at += 1;
    }
    let instruments = |unit: &str| {
        ["-Cinstrument-coverage", "-Zinstrument-coverage"]
            .iter()
            .any(|flag| unit == *flag || unit.starts_with(&format!("{flag}=")))
    };
    if !units.iter().any(|(unit, _)| instruments(unit)) {
        return None;
    }
    let added = |unit: &str| {
        instruments(unit)
            || matches!(
                unit,
                "--cfg=coverage"
                    | "--cfg=coverage_nightly"
                    | "--cfg=trybuild_no_target"
                    | "-Cllvm-args=--runtime-counter-relocation"
                    | "-Cllvm-args=--instrprof-atomic-counter-update-all"
            )
            || unit.starts_with("-Zcoverage-options=")
    };
    Some(
        units
            .into_iter()
            .filter(|(unit, _)| !added(unit))
            .flat_map(|(_, words)| words)
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(vars: &[(&str, &str)]) -> Vec<(String, String)> {
        vars.iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect()
    }

    fn changed(vars: &[(&str, &str)]) -> Vec<(String, Option<String>)> {
        changes(&environment(vars))
    }

    fn set(name: &str, value: &str) -> (String, Option<String>) {
        (name.to_string(), Some(value.to_string()))
    }

    fn removed(name: &str) -> (String, Option<String>) {
        (name.to_string(), None)
    }

    /// What `cargo llvm-cov show-env` 0.9.1 sets, its wrapper among it.
    #[test]
    fn show_envs_wrapper_and_variables_are_left_out() {
        let show_env = [
            ("LLVM_PROFILE_FILE", "/work/target/pricing-%p-%8m.profraw"),
            ("__CARGO_LLVM_COV_RUSTC_WRAPPER", "1"),
            (
                "__CARGO_LLVM_COV_RUSTC_WRAPPER_RUSTFLAGS",
                "-Cinstrument-coverage\x1f--cfg=coverage",
            ),
            ("__CARGO_LLVM_COV_RUSTC_WRAPPER_CRATE_NAMES", "pricing"),
            ("RUSTC_WRAPPER", "/opt/homebrew/bin/cargo-llvm-cov"),
            ("CARGO_LLVM_COV", "1"),
            ("CARGO_LLVM_COV_SHOW_ENV", "1"),
            ("CARGO_LLVM_COV_TARGET_DIR", "/work/target"),
            ("PATH", "/usr/bin"),
            ("RUSTFLAGS", "-D warnings"),
        ];
        assert_eq!(
            changed(&show_env),
            vec![
                removed("RUSTC_WRAPPER"),
                removed("LLVM_PROFILE_FILE"),
                removed("__CARGO_LLVM_COV_RUSTC_WRAPPER"),
                removed("__CARGO_LLVM_COV_RUSTC_WRAPPER_RUSTFLAGS"),
                removed("__CARGO_LLVM_COV_RUSTC_WRAPPER_CRATE_NAMES"),
                removed("CARGO_LLVM_COV"),
                removed("CARGO_LLVM_COV_SHOW_ENV"),
                removed("CARGO_LLVM_COV_TARGET_DIR"),
            ]
        );
        // The user's own wrapper, which cargo-llvm-cov ran in turn, is Cargo's again.
        let with_sccache = [
            ("__CARGO_LLVM_COV_RUSTC_WRAPPER", "1"),
            ("__CARGO_LLVM_COV_RUSTC_WRAPPER_PRE_EXISTING", "sccache"),
            ("RUSTC_WRAPPER", "/opt/homebrew/bin/cargo-llvm-cov"),
        ];
        assert_eq!(changed(&with_sccache)[0], set("RUSTC_WRAPPER", "sccache"));
    }

    #[test]
    fn rustflags_that_instrument_lose_it_and_keep_the_rest() {
        assert_eq!(
            changed(&[(
                "RUSTFLAGS",
                "-D warnings -C instrument-coverage --cfg=coverage --cfg coverage_nightly \
                 -Z coverage-options=branch -C opt-level=1"
            )]),
            vec![set("RUSTFLAGS", "-D warnings -C opt-level=1")]
        );
        assert_eq!(
            changed(&[(
                "CARGO_ENCODED_RUSTFLAGS",
                "-Cinstrument-coverage\x1f--cfg=coverage\x1f--cfg=trybuild_no_target\x1f-Ctarget-cpu=native"
            )]),
            vec![set("CARGO_ENCODED_RUSTFLAGS", "-Ctarget-cpu=native")]
        );
        assert_eq!(
            changed(&[(
                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS",
                "-Zinstrument-coverage -C codegen-units=1"
            )]),
            vec![set(
                "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS",
                "-C codegen-units=1"
            )]
        );
        assert_eq!(
            changed(&[("RUSTDOCFLAGS", "-C instrument-coverage=all")]),
            vec![set("RUSTDOCFLAGS", "")]
        );
    }

    /// Flags that don't instrument stay as they are, a `cfg(coverage)` of the user's own too, and
    /// with nothing of a coverage tool's set nothing changes.
    #[test]
    fn nothing_changes_without_instrumentation() {
        assert_eq!(
            changed(&[
                ("RUSTFLAGS", "--cfg=coverage -C target-cpu=native"),
                ("RUSTC_WRAPPER", "sccache"),
                ("PATH", "/usr/bin"),
            ]),
            vec![]
        );
    }
}
