//! `mutants`, as every edition lists them: each mutant a run would find, with what each set of
//! operators would add to a run's time, from the last run's tests' times or, with `--estimate`, a
//! coverage pass of its own.

use std::process::ExitCode;

use tastic_output::untrusted;

use super::{Commanding, Options, Parsed};
use crate::failure::Failure;
use crate::project::Project;
use crate::report;
use crate::run::Report;
use crate::test_times::TestTimes;

/// `mutants`: lists each mutant a run would find, or those on the `--at` lines, then any estimates
/// of a run's time and the count; without `--at`, the code it didn't mutate too.
pub fn mutants<E: Commanding>(parsed: &Parsed<E>) -> Result<ExitCode, Failure> {
    let dir = parsed.positional.first().map_or(".", String::as_str);
    let project = E::default().read(dir)?;
    let estimates = if parsed.estimate {
        measured_estimates::<E>(parsed, &project)?
    } else if parsed.operators_given.is_some() {
        vec![recorded_estimate::<E>(parsed, &project)?]
    } else {
        Vec::new()
    };
    let found = E::default().find(&project, &parsed.operators, &E::run_own(&parsed.own))?;
    let mut listed: Vec<&crate::sites::Mutant> = if parsed.at.is_empty() {
        found.mutants.iter().collect()
    } else {
        let lines = E::at_files(&parsed.at, &project, &found)?;
        let on = E::at_on(&lines, &found, &|_| true, &project.given)?;
        found
            .mutants
            .iter()
            .filter(|mutant| on.contains(&mutant.id))
            .collect()
    };
    by_place(&mut listed);
    for mutant in &listed {
        let function = &found.functions[mutant.function];
        stdout_line!(
            "{} {}:{}:{} {} {} in {}{}",
            mutant.id,
            untrusted::value(&mutant.file.display().to_string()),
            mutant.line,
            mutant.column,
            mutant.operator,
            untrusted::escape(&crate::words::plain(
                &crate::words::advise::<E::Idioms>(
                    mutant,
                    &function.name,
                    &Default::default(),
                    &[],
                )
                .change
            )),
            untrusted::value(&function.path),
            mutant
                .near_unsafe
                .map(|near| format!(" (near unsafe: {near})"))
                .unwrap_or_default()
        );
    }
    for estimate in &estimates {
        stdout_line!("{estimate}");
    }
    stdout_line!("{}", crate::amounts::count(listed.len(), "mutant"));
    // What wasn't mutated is counted over the package, not the lines `--at` asked for.
    if !parsed.at.is_empty() {
        return Ok(ExitCode::SUCCESS);
    }
    for line in not_mutated(&found) {
        stdout_line!("{line}");
    }
    Ok(ExitCode::SUCCESS)
}

/// What `mutants` says after its count of the code it found and didn't mutate: around unsafe code,
/// const code, then by each `cfg` the build doesn't have.
fn not_mutated<X: crate::edition::Extension>(found: &crate::sites::Crate<X>) -> Vec<String> {
    let unsafe_code = (found.not_mutated_unsafe > 0).then(|| {
        format!(
            "not mutated: unsafe ({}): --unsafe=enclosing or --unsafe=all includes them",
            found.not_mutated_unsafe
        )
    });
    let not_built = found
        .not_built
        .iter()
        .map(|(cfg, count)| format!("not built here: `{}` ({count})", untrusted::value(cfg)));
    unsafe_code
        .into_iter()
        .chain(report::not_mutated_const(&found.not_mutated_const))
        .chain(not_built)
        .collect()
}

/// `mutants`' order, as every edition lists them (the contract's decision 34): by file, then line,
/// then column, as each line shows them, and mutants at one place in the order they were found.
fn by_place(mutants: &mut [&crate::sites::Mutant]) {
    mutants.sort_by(|a, b| {
        (&a.file, a.line, a.column, a.ordinal).cmp(&(&b.file, b.line, b.column, b.ordinal))
    });
}

/// Where a package's tests' times are kept: beside its last run's record.
fn test_times_file<E: Commanding>(project: &Project<E>) -> std::path::PathBuf {
    project.mutastic_dir().join(crate::test_times::FILE)
}

/// Keeps what a whole run's coverage pass measured, for `mutants --operators` to estimate from. An
/// estimate is a convenience: a record that can't be written leaves the next one saying there's
/// none, and the run goes on.
pub fn keep_test_times<E: Commanding>(report: &Report<E>) {
    let record = TestTimes {
        kind: crate::test_times::Kind::Run,
        at: report::files::utc(report.started),
        operators: crate::test_times::joined(&report.operators),
        code: crate::test_times::code(&report.found),
        base: report.found.mutants.iter().map(|m| m.id.clone()).collect(),
        sites: report.measured.clone(),
    };
    let _ = record.write(&test_times_file::<E>(&report.project));
}

/// `mutants --operators=…`: what the set listed adds to the tests' time over the last run's, from
/// its record, or why there's no estimate. Nothing is built or run.
fn recorded_estimate<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
) -> Result<String, Failure> {
    let Some(record) = TestTimes::read(&test_times_file::<E>(project)) else {
        return Ok(crate::test_times::NO_RECORD.to_string());
    };
    // As a run would find them, with the project's ignores and rules: a skipped mutant costs
    // nothing.
    let (found, _) = crate::engine::find_for_run(
        &E::default(),
        project,
        &crate::command::options::<E>(parsed, Vec::new()),
    )?;
    let now = crate::test_times::Now {
        code: &crate::test_times::code(&found),
        configured: &crate::test_times::joined(&parsed.run_operators),
        mutants: &found.mutants,
    };
    Ok(record.against(&now, crate::command::set_named::<E>))
}

/// `mutants --estimate`: one coverage pass with every mutant's site measured and no mutant run,
/// kept as the record the next `mutants --operators` estimates from, then what each of the
/// defaults, stronger and all would take.
fn measured_estimates<E: Commanding>(
    parsed: &Parsed<E>,
    project: &Project<E>,
) -> Result<Vec<String>, Failure> {
    let started = std::time::SystemTime::now();
    let progress = crate::command::start::<E>(parsed, false);
    progress.package(&project.package);
    let under = |set: &str| -> Result<Options<E>, Failure> {
        let mut options = crate::command::options::<E>(parsed, Vec::new());
        options.operators = crate::cli::operators::<E>(set)?;
        Ok(options)
    };
    let sites = crate::engine::estimate(&E::default(), project, &under("all")?, &|step| {
        progress.step(step)
    })?;
    progress.finished();
    let mut configured = crate::command::options::<E>(parsed, Vec::new());
    configured.operators = parsed.run_operators.clone();
    let (base, _) = crate::engine::find_for_run(&E::default(), project, &configured)?;
    let record = TestTimes {
        kind: crate::test_times::Kind::CoveragePass,
        at: report::files::utc(started),
        operators: crate::test_times::joined(&parsed.run_operators),
        code: crate::test_times::code(&base),
        base: base.mutants.iter().map(|m| m.id.clone()).collect(),
        sites,
    };
    let _ = record.write(&test_times_file::<E>(project));
    ["defaults", "stronger", "all"]
        .into_iter()
        .map(|set| {
            let (found, _) = crate::engine::find_for_run(&E::default(), project, &under(set)?)?;
            Ok(record.whole_set(set, &found.mutants))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After its count, `mutants` names the code it didn't mutate, each kind on a line of its own,
    /// and nothing when it mutated everything it found.
    #[test]
    fn the_code_not_mutated_follows_the_count() {
        let mut found = crate::sites::Crate::<()>::default();
        assert!(not_mutated(&found).is_empty());
        found.not_mutated_unsafe = 2;
        found.not_mutated_const.insert("LIMIT".to_string(), 1);
        found.not_built.insert("cfg(windows)".to_string(), 3);
        assert_eq!(
            not_mutated(&found),
            [
                "not mutated: unsafe (2): --unsafe=enclosing or --unsafe=all includes them",
                "not mutated: const (1), in `LIMIT` (1); const code is worked out when the crate \
                 compiles, so a run can't switch it",
                "not built here: `cfg(windows)` (3)",
            ]
        );
    }
}
