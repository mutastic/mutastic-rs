//! The repository's own tasks, as `cargo xtask <task>`: `tiers`, which checks that each test is
//! in its tier; `tiers --list`, which says each test's tier; and `tiers --skips`, the names of the
//! integration tests kept where they are, which the tiers' commands skip or run by name.

mod tiers;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or(Path::new("."));
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["tiers"] => check(root),
        ["tiers", "--list"] => list(root),
        ["tiers", "--skips"] => print(tiers::skips(root)),
        _ => {
            eprintln!(
                "xtask: the tasks are `tiers`, `tiers --list` and `tiers --skips`; try: cargo xtask tiers"
            );
            ExitCode::from(2)
        }
    }
}

fn check(root: &Path) -> ExitCode {
    let checked = match tiers::check(root) {
        Ok(checked) => checked,
        Err(error) => {
            eprintln!("xtask: {error}");
            return ExitCode::from(2);
        }
    };
    say_parked(&checked.parked);
    if checked.reports.is_empty() {
        println!("tiers: each unit test reaches nothing banned, and each end-to-end test does");
        return ExitCode::SUCCESS;
    }
    for report in &checked.reports {
        println!("{report}");
    }
    println!(
        "tiers: {} tests are in the wrong tier. A test that starts a process, opens a connection, waits on the clock or writes into the sources goes in its crate's tests/e2e/main.rs, or a `mod e2e` beside the private items or tests it needs; every other test stays out of them.",
        checked.reports.len()
    );
    ExitCode::FAILURE
}

/// Says which `#[ignore]`d tests no tier and no end-to-end test runs, so none is left there unseen.
fn say_parked(parked: &[String]) {
    if parked.is_empty() {
        return;
    }
    println!(
        "tiers: {} ignored tests run only when asked with --ignored, as their reasons say:",
        parked.len()
    );
    for test in parked {
        println!("    {test}");
    }
}

fn list(root: &Path) -> ExitCode {
    print(tiers::list(root))
}

/// Prints each line, or the error.
fn print(lines: Result<Vec<String>, String>) -> ExitCode {
    match lines {
        Ok(lines) => {
            lines.iter().for_each(|line| println!("{line}"));
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("xtask: {error}");
            ExitCode::from(2)
        }
    }
}
