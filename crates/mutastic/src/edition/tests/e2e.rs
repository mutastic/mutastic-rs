//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

#[test]
fn each_build_file_picks_its_edition() {
    for (file, edition) in [
        ("Cargo.toml", Edition::Rust),
        ("pom.xml", Edition::Java),
        ("build.gradle", Edition::Java),
        ("build.gradle.kts", Edition::Java),
        ("settings.gradle", Edition::Java),
        ("settings.gradle.kts", Edition::Java),
    ] {
        let dir = tree(&[file]);
        let route = route(&dir).unwrap();
        assert_eq!(
            (route.edition, route.build, route.project.as_deref()),
            (edition, Some(file), Some(dir.as_path())),
            "{file}"
        );
        std::fs::remove_dir_all(dir).ok();
    }
}

#[test]
fn a_mixed_tree_is_decided_by_the_directory_pointed_at() {
    let dir = tree(&[
        "settings.gradle.kts",
        "app/build.gradle.kts",
        "app/src/main/java/App.java",
        "native/build.gradle.kts",
        "native/src/main/rust/Cargo.toml",
        "native/src/main/rust/tictactoe/lib.rs",
        "native/src/main/rust/target/debug/Cargo.toml",
    ]);
    let at = |relative: &str| {
        let route = route(&dir.join(relative)).unwrap();
        (route.edition, route.project.unwrap())
    };
    assert_eq!(at(""), (Edition::Java, dir.clone()));
    assert_eq!(at("app/src/main/java"), (Edition::Java, dir.join("app")));
    assert_eq!(at("native"), (Edition::Java, dir.join("native")));
    let crate_dir = dir.join("native/src/main/rust");
    assert_eq!(
        at("native/src/main/rust"),
        (Edition::Rust, crate_dir.clone())
    );
    assert_eq!(
        at("native/src/main/rust/tictactoe"),
        (Edition::Rust, crate_dir)
    );
    let java = route(&dir).unwrap();
    assert_eq!(
        nested(&dir, Edition::Java),
        vec![PathBuf::from("native/src/main/rust")]
    );
    assert_eq!(
        nested_note(".", &java).unwrap().lines().last().unwrap(),
        "  mutastic run native/src/main/rust"
    );
    let rust = route(&dir.join("native/src/main/rust")).unwrap();
    assert_eq!(nested_note(".", &rust), None);
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn both_editions_in_one_directory_is_the_persons_to_choose() {
    let dir = tree(&["Cargo.toml", "pom.xml"]);
    let error = route(&dir).unwrap_err().message;
    assert!(
        error.contains("--edition=rust or --edition=java"),
        "{error}"
    );
    std::fs::remove_dir_all(dir).ok();
}

#[test]
fn no_build_file_anywhere_is_the_rust_editions_to_answer() {
    // The filesystem's root has no build file on any machine CI runs on.
    let route = route(Path::new("/")).unwrap();
    assert_eq!((route.edition, route.project), (Edition::Rust, None));
}
