//! The tiers read from small crates written to a temporary directory, each one target.

use std::path::{Path, PathBuf};

use super::workspace::{Kind, Package, Target};
use super::{checked, read, skips_of};

/// A crate named `sample` in a directory of its own, its library's root `src/lib.rs` written as
/// `library`, and its other files as `files` say.
fn sample(name: &str, library: &str, files: &[(&str, &str)]) -> (PathBuf, Vec<Package>) {
    let root = std::env::temp_dir().join(format!("xtask-tiers-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut targets = vec![Target {
        kind: Kind::Library,
        name: "sample".into(),
        root: root.join("src/lib.rs"),
    }];
    for (path, text) in [("src/lib.rs", library)].iter().chain(files) {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        // Cargo's test crates: `tests/x.rs` and `tests/x/main.rs`, not their modules.
        let test = path.strip_prefix("tests/").and_then(|rest| {
            let flat = rest.strip_suffix(".rs").filter(|name| !name.contains('/'));
            rest.strip_suffix("/main.rs").or(flat)
        });
        if let Some(test) = test {
            targets.push(Target {
                kind: Kind::Test,
                name: test.into(),
                root: file,
            });
        }
    }
    let package = Package {
        name: "sample".into(),
        dependencies: Vec::new(),
        targets,
    };
    (root, vec![package])
}

/// What the tiers say of the crate `sample` writes, each report's first line.
fn said(name: &str, library: &str, files: &[(&str, &str)]) -> Vec<String> {
    let (root, packages) = sample(name, library, files);
    let reports = checked(&root, &read(packages).unwrap());
    std::fs::remove_dir_all(&root).unwrap();
    reports
        .iter()
        .map(|report| report.lines().next().unwrap().to_owned())
        .collect()
}

/// The whole of the one report the tiers make of the crate.
fn report(name: &str, library: &str) -> String {
    let (root, packages) = sample(name, library, &[]);
    let mut reports = checked(&root, &read(packages).unwrap());
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(reports.len(), 1, "{reports:?}");
    reports.remove(0)
}

#[test]
fn a_test_that_calls_a_helper_that_starts_a_process_names_the_way_there() {
    let library = "use std::process::Command;\n\
                   fn helper() { inner(); }\n\
                   fn inner() { Command::new(\"git\").status().ok(); }\n\
                   #[test]\n\
                   fn spawns() { helper(); }\n";
    let said = report("helper", library);
    assert_eq!(
        said,
        "sample: spawns (src/lib.rs:5) isn't a unit test:\n    \
         src/lib.rs:5: spawns calls helper\n    \
         src/lib.rs:2: helper calls inner\n    \
         src/lib.rs:3: inner starts a process (std::process::Command)\n"
    );
}

#[test]
fn a_test_that_reaches_nothing_banned_is_a_unit_test() {
    let library = "fn add(a: u8, b: u8) -> u8 { a + b }\n\
                   #[test]\n\
                   fn adds() { assert_eq!(add(1, 2), 3); }\n";
    assert_eq!(said("pure", library, &[]), Vec::<String>::new());
}

#[test]
fn an_end_to_end_test_must_reach_something_banned() {
    let library = "#[cfg(test)]\nmod e2e {\n\
                   #[test]\n\
                   fn sleeps() { std::thread::sleep(std::time::Duration::from_millis(1)); }\n\
                   #[test]\n\
                   fn adds() { assert_eq!(1 + 1, 2); }\n}\n";
    assert_eq!(
        said("e2e", library, &[]),
        [
            "sample: e2e::adds (src/lib.rs:6) is in the end-to-end tier, but reaches nothing a unit \
          test may not do: move it to the unit tier"
        ]
    );
}

#[test]
fn the_end_to_end_test_crate_holds_its_modules_under_its_name() {
    let main = "#[path = \".\"]\nmod e2e {\n    mod run;\n}\n";
    let run = "#[test]\nfn listens() { std::net::TcpListener::bind(\"127.0.0.1:0\").unwrap(); }\n\
               #[test]\nfn adds() { assert_eq!(1 + 1, 2); }\n";
    let files = [("tests/e2e/main.rs", main), ("tests/e2e/run.rs", run)];
    assert_eq!(
        said("binary", "", &files),
        [
            "sample: e2e::run::adds (tests/e2e/run.rs:4) is in the end-to-end tier, but reaches \
          nothing a unit test may not do: move it to the unit tier"
        ]
    );
}

#[test]
fn a_unit_test_named_for_the_end_to_end_tier_would_be_skipped() {
    let library = "#[test]\nfn reads_e2e_files() {}\n";
    let said = said("named", library, &[]);
    assert!(
        said[0].starts_with("sample: reads_e2e_files (src/lib.rs:2) is a unit test with `e2e`"),
        "{said:?}"
    );
}

#[test]
fn a_sleep_imported_through_its_module_and_a_glob_is_found() {
    let library = "use std::thread;\n\
                   fn pause() { thread::sleep(std::time::Duration::ZERO); }\n\
                   #[cfg(test)]\nmod tests {\n    use super::*;\n\
                   #[test]\n    fn pauses() { pause(); }\n}\n";
    let said = report("glob", library);
    assert!(
        said.ends_with("src/lib.rs:2: pause sleeps (std::thread::sleep)\n"),
        "{said}"
    );
}

#[test]
fn tokio_s_sleep_waits_only_off_its_paused_clock() {
    let library = "#[tokio::test]\nasync fn waits() { tokio::time::sleep(D).await; }\n\
                   #[tokio::test(start_paused = true)]\nasync fn paused() { tokio::time::sleep(D).await; }\n";
    let said = said("paused", library, &[]);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("sample: waits "), "{said:?}");
}

#[test]
fn a_loop_that_reads_the_clock_and_waits_is_a_busy_wait() {
    let library = "use std::time::Instant;\n\
                   fn polls(r: &R) { let s = Instant::now(); loop { if s.elapsed() > T { break; } r.try_recv(); } }\n\
                   fn counts() { let s = Instant::now(); while s.elapsed() < T { work(); } }\n\
                   #[test]\nfn polled() { polls(&R); }\n\
                   #[test]\nfn counted() { counts(); }\n";
    let said = report("busy", library);
    assert!(said.starts_with("sample: polled "), "{said}");
    assert!(
        said.contains("polls waits on the clock (a loop that reads Instant and waits)"),
        "{said}"
    );
}

#[test]
fn a_write_into_the_sources_is_found_and_one_into_the_build_directory_isn_t() {
    let library = "use std::path::Path;\n\
                   #[test]\nfn writes() {\n\
                   let here = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"golden.txt\");\n\
                   std::fs::write(&here, \"\").unwrap();\n}\n\
                   #[test]\nfn builds() {\n\
                   let kept = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"../target/kept\");\n\
                   std::fs::write(&kept, \"\").unwrap();\n}\n";
    let said = report("writes", library);
    assert!(said.starts_with("sample: writes "), "{said}");
    assert!(
        said.contains("writes writes into the source tree"),
        "{said}"
    );
}

#[test]
fn a_method_of_what_a_call_returns_is_reached() {
    let library = "pub struct Runner;\n\
                   impl Runner { pub fn run(&self) { std::process::Command::new(\"cargo\"); } }\n\
                   pub fn runner() -> Runner { Runner }\n\
                   pub struct Quiet;\n\
                   impl Quiet { pub fn run(&self) {} }\n\
                   #[test]\nfn runs() { runner().run(); }\n\
                   #[test]\nfn quiet() { Quiet.run(); }\n";
    let said = report("returned", library);
    assert!(said.starts_with("sample: runs "), "{said}");
    assert!(said.contains("runs calls Runner::run"), "{said}");
}

#[test]
fn a_test_s_fake_is_reached_only_where_the_test_hands_it_on() {
    let library = "pub trait Host { fn run(&self); }\n\
                   pub fn drive(host: &dyn Host) { host.run(); }\n\
                   pub struct Real;\n\
                   impl Host for Real { fn run(&self) { std::process::Command::new(\"cargo\"); } }\n\
                   #[cfg(test)]\nmod tests {\n    use super::*;\n\
                   struct Fake;\n    impl Host for Fake { fn run(&self) {} }\n\
                   #[test]\n    fn drives_a_fake() { drive(&Fake); }\n}\n";
    let said = report("fake", library);
    assert!(said.starts_with("sample: tests::drives_a_fake "), "{said}");
    assert!(said.contains("drive calls Real::run"), "{said}");
}

#[test]
fn the_named_in_place_packages_integration_tests_are_their_skips() {
    let library = "#[test]\nfn spawns() { std::process::Command::new(\"git\"); }\n";
    let (root, packages) = sample("skips", library, &[]);
    let mut read = read(packages).unwrap();
    read.named_in_place = vec!["sample".into()];
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(skips_of(&read), ["spawns"]);
    assert_eq!(checked(Path::new("/"), &read), Vec::<String>::new());
}

#[test]
fn a_harness_free_test_crate_s_main_is_its_test() {
    let main = "fn main() { std::process::Command::new(\"cargo\"); }\n";
    let said = said("harness", "", &[("tests/wrapper.rs", main)]);
    assert!(
        said[0].starts_with("sample: main (tests/wrapper.rs:1) isn't a unit test"),
        "{said:?}"
    );
}

#[test]
fn the_workspace_s_packages_are_read_from_cargo_metadata() {
    let metadata = serde_json::json!({"packages": [
        {"name": "proptastic-cli", "dependencies": [{"name": "proptastic-hosts"}, {"name": "regex"}],
         "targets": [{"kind": ["lib"], "name": "proptastic_cli", "src_path": "/w/src/lib.rs"},
                     {"kind": ["test"], "name": "e2e", "src_path": "/w/tests/e2e/main.rs"},
                     {"kind": ["bench"], "name": "speed", "src_path": "/w/benches/speed.rs"}]},
        {"name": "proptastic-hosts", "dependencies": [], "targets": [
            {"kind": ["bin"], "name": "hosts", "src_path": "/h/src/main.rs"}]}
    ]});
    let packages = super::workspace::from_metadata(&metadata);
    assert_eq!(packages[0].name, "proptastic_cli");
    assert_eq!(packages[0].dependencies, ["proptastic_hosts"]);
    let kinds: Vec<Kind> = packages[0]
        .targets
        .iter()
        .map(|target| target.kind)
        .collect();
    assert_eq!(kinds, [Kind::Library, Kind::Test]);
    assert_eq!(packages[1].targets[0].kind, Kind::Binary);
}

#[test]
fn a_write_in_a_bless_mode_is_the_bless_mode_s_and_the_tiers_mustn_t_set_it() {
    let library = "use std::path::Path;\n\
                   #[test]\nfn blesses() {\n\
                   let golden = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"golden.txt\");\n\
                   if std::env::var_os(\"BLESS\").is_some() { std::fs::write(&golden, \"\").unwrap(); }\n}\n";
    let library = format!(
        "{library}#[test]\nfn blesses_by_a_local() {{\n\
         let writing = std::env::var(\"WRITE\").is_ok();\n\
         let golden = Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"golden.txt\");\n\
         if writing {{ std::fs::write(&golden, \"\").unwrap(); }}\n}}\n"
    );
    let (root, packages) = sample("bless", &library, &[]);
    let read = read(packages).unwrap();
    assert_eq!(checked(&root, &read), Vec::<String>::new());
    std::fs::write(
        root.join("justfile"),
        "test-unit:\n    BLESS=1 cargo test\n\nother:\n    BLESS=1 true\n",
    )
    .unwrap();
    let said = super::blessing_in_tiers(&root, &read);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("sets BLESS"), "{said:?}");
}

#[test]
fn an_ignored_test_says_why_or_is_run_again_by_an_end_to_end_test() {
    let library = "#[test]\n#[ignore]\nfn bare() { std::process::Command::new(\"git\"); }\n\
                   #[test]\n#[ignore = \"slow\"]\nfn parked() {}\n\
                   #[test]\n#[ignore]\nfn case() {}\n\
                   #[cfg(test)]\nmod e2e {\n\
                   #[test]\n    fn reruns() { std::process::Command::new(\"me\").arg(\"case\"); }\n}\n";
    let (root, packages) = sample("ignored", library, &[]);
    let read = read(packages).unwrap();
    let said = checked(&root, &read);
    let parked = super::parked(&root, &read);
    std::fs::remove_dir_all(&root).unwrap();
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].starts_with("sample: bare (src/lib.rs:3) is `#[ignore]`d without a reason"),
        "{said:?}"
    );
    assert_eq!(parked, ["sample: parked (src/lib.rs:6): slow"]);
}

#[test]
fn a_rerun_s_filter_picks_its_ignored_tests_as_libtest_would() {
    use super::filters;
    assert!(filters(
        "follows::does_not_follow",
        "follows::does_not_follow"
    ));
    assert!(filters(
        "asynchronous::{module}::totals",
        "asynchronous::workers::totals"
    ));
    assert!(filters("threads::alongside_", "threads::alongside_first"));
    assert!(!filters("totals", "asynchronous::workers::ledger"));
    assert!(!filters("c1", "conformance::c1"));
    assert!(!filters("searches", "e2e::searches::the_command_line"));
    assert!(!filters(
        "::totals{x}asynchronous",
        "asynchronous::workers::totals"
    ));
}
