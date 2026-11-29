//! A run split across machines, put back together, as `mutastic-core`'s
//! [`shares`](mutastic_core::shares) does it for every edition, with the Rust edition's own: the
//! code a run tests is its Rust files and Cargo manifests, a share's code includes the features its
//! build's arguments turned on, and the whole run's mutants are found as a Rust run finds them.

use std::path::Path;
use std::time::Duration;

use serde_json::json;

use crate::engine::{self, Options, Progress, Report};
use crate::failure::Failure;
use crate::rust_edition::Rust;
use crate::workspace::Project;

pub use mutastic_core::shares::{forget, keep, whole, Shard, Shares, Tag, Whole, EVENTS};

/// The share `shard` names of a run of `code`, by this mutastic.
pub fn tag(shard: Shard, code: String) -> Tag {
    mutastic_core::shares::tag::<Rust>(shard, code)
}

/// A hash of the code a run tests: every Rust file and Cargo manifest in the workspace, by its
/// path and its bytes, skipping what mutastic's copy skips (`.git` and the target directory). The
/// same in every share of one run, and in the run that puts them together.
pub fn code(project: &Project) -> Result<String, Failure> {
    mutastic_core::shares::code(project, &|path: &Path| {
        path.file_name() == Some("Cargo.toml".as_ref()) || path.extension() == Some("rs".as_ref())
    })
}

/// What a share ran on: the code, and the features the build's arguments turned on.
pub fn share_code(project: &Project) -> Result<String, Failure> {
    let code = code(project)?;
    let features = crate::build_args::share_features(project);
    if features.is_empty() {
        return Ok(code);
    }
    Ok(crate::record::code_without(&code, &[features]))
}

/// The whole run of `project`, whose code hashes to `code`: the mutants found as a run with
/// `options` finds them, none run, each with its share's result, told to `progress` as a run
/// tells it.
pub fn whole_run(
    shares: &Shares,
    project: &Project,
    code: &str,
    options: &Options,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Report, Failure> {
    shares.of(project, code)?;
    let (found, stale_ignores) = engine::find_for_run(project, options)?;
    let results = shares.results(&found)?;
    let summary = shares.summary();
    progress(Progress::FromShares {
        summary: &summary,
        mutants: results.len(),
    });
    let order: Vec<usize> = (0..found.mutants.len()).collect();
    let files = engine::Files::new(&found, &order);
    for result in &results {
        files.finished((&found, project), result, (0, Duration::ZERO), progress);
    }
    let profile = shares.profile();
    let run = Whole {
        stale_ignores,
        threshold: options.threshold,
        operators: options.operators.clone(),
        left_out: options.exclude_tests.clone(),
        started_at: engine::clock(),
        ext: crate::rust_model::Run {
            rustc: shares.toolchain(),
            unsafe_mode: options.unsafe_mode,
            profile: json!({
                "opt_level": profile["optLevel"],
                "overflow_checks": profile["overflowChecks"],
                "debug_assertions": profile["debugAssertions"],
            }),
        },
    };
    Ok(shares.report(project, (found, results), run))
}

#[cfg(test)]
mod tests {
    use super::Shard;

    #[test]
    fn a_share_is_read_as_n_of_m() {
        assert_eq!(Shard::parse("2/4"), Ok(Shard { number: 2, of: 4 }));
        assert_eq!(Shard::parse("1/1"), Ok(Shard { number: 1, of: 1 }));
        assert_eq!(Shard::parse("64/64"), Ok(Shard { number: 64, of: 64 }));
        for wrong in ["0/4", "5/4", "1/65", "1/0", "a/4", "2", "2/4/8", "-1/4", ""] {
            assert!(Shard::parse(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn each_mutant_is_in_exactly_one_share() {
        let ids: Vec<String> = (0..500u32)
            .map(|n| format!("m{:08x}", n.wrapping_mul(2_654_435_761)))
            .collect();
        for of in 1..=7 {
            let mut sizes = vec![0; of];
            for id in &ids {
                let holding: Vec<usize> = (1..=of)
                    .filter(|&number| Shard { number, of }.holds(id))
                    .collect();
                assert_eq!(holding.len(), 1, "{id} in {holding:?} of {of}");
                sizes[holding[0] - 1] += 1;
            }
            // Dealt by a hash, every share gets some.
            assert!(sizes.iter().all(|&size| size > 0), "{sizes:?}");
        }
    }

    #[test]
    fn the_deal_is_the_ids_own_digits() {
        // `m…0` and `m…2` are even, `m…7` odd: the same on every machine and every Rust.
        let half = |number| Shard { number, of: 2 };
        assert!(half(1).holds("mc9e13290"));
        assert!(half(2).holds("mb2f8ae57"));
        assert!(Shard { number: 3, of: 3 }.holds("m00000005"));
    }

    #[test]
    fn a_whole_number_keeps_its_value_where_json_can() {
        assert_eq!(super::whole(-3), serde_json::json!(-3));
        assert_eq!(super::whole(u64::MAX as i128), serde_json::json!(u64::MAX));
        assert_eq!(super::whole(i128::MAX), serde_json::json!(u64::MAX));
        assert_eq!(super::whole(i128::MIN), serde_json::json!(i64::MIN));
    }
}
