//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// A run of mutants named by id finds them under every operator, but counts the const code it
/// leaves out under the run's own, as a run of every mutant does: `[0u8; 48]`, which only a
/// stronger operator mutates, is left out of neither default run.
#[test]
fn a_run_by_id_counts_const_code_by_the_runs_operators() {
    let workspace =
        std::env::temp_dir().join(format!("mutastic-only-const-{}", std::process::id()));
    std::fs::create_dir_all(workspace.join("src")).unwrap();
    let source = "pub const TAIL: [u8; 48] = [0u8; 48];\n\
                  pub const LIMIT: u32 = 2 + 3;\n\
                  pub fn fits(items: u32) -> bool { items <= LIMIT }\n";
    std::fs::write(workspace.join("src/lib.rs"), source).unwrap();
    let project = Project {
        given: workspace.display().to_string(),
        workspace: workspace.clone(),
        target: PathBuf::new(),
        package: "shop".into(),
        package_dir: PathBuf::new(),
        roots: vec!["src/lib.rs".into()],
        ext: crate::rust_model::Package {
            version: "0.1.0".into(),
            targets: Vec::new(),
            crate_name: "shop".into(),
            edition: "2021".into(),
            features: Default::default(),
            members: Default::default(),
            properties: Default::default(),
            cargo_env: Vec::new(),
        },
    };
    let every = find_all(&project);
    let options = |only: Vec<String>| Options {
        only,
        among: None,
        operators: sites::DEFAULTS.to_vec(),
        threshold: 0.0,
        workers: 1,
        since: None,
        rules: Vec::new(),
        suggestions: false,
        shard: None,
        force_coverage: false,
        catches: Catches::default(),
        exclude_tests: Vec::new(),
        audit_arid: false,
        timeout_ceiling: None,
        history: mutastic_core::watch::History::default(),
        own: UnsafeMode::Skip,
    };
    let (whole, _) = find_for_run(&project, &options(Vec::new())).unwrap();
    let named = vec![every.mutants[0].id.clone()];
    let (by_id, _) = find_for_run(&project, &options(named)).unwrap();
    std::fs::remove_dir_all(&workspace).ok();
    assert!(
        every
            .not_mutated_const
            .get("TAIL")
            .is_some_and(|&count| count > 0),
        "a stronger operator mutates the const array: {:?}",
        every.not_mutated_const
    );
    assert_eq!(whole.not_mutated_const.get("TAIL"), None);
    assert_eq!(by_id.not_mutated_const, whole.not_mutated_const);
    assert_eq!(
        by_id.mutants.len(),
        every.mutants.len(),
        "an id names any mutant"
    );
}
