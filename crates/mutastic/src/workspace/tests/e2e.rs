//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

/// A workspace that keeps a fixture out of it, as mutastic's own does: in the copy, Cargo
/// takes the fixture for a package on its own, as it does in the workspace.
#[test]
fn an_excluded_package_stands_alone_in_the_copy() {
    let root = std::env::temp_dir().join(format!("mutastic-excluded-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write(
        "Cargo.toml",
        "[workspace]\nmembers = [\"app\"]\nexclude = [\"fixtures\"]\nresolver = \"2\"\n",
    );
    let package = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    write("app/Cargo.toml", &package("app"));
    write("app/src/lib.rs", "");
    write("fixtures/inner/Cargo.toml", &package("inner"));
    write("fixtures/inner/src/lib.rs", "");
    // A workspace of its own among the fixtures, whose packages are its members.
    write(
        "fixtures/nested/Cargo.toml",
        "[workspace]\nmembers = [\"part\"]\nresolver = \"2\"\n",
    );
    write("fixtures/nested/part/Cargo.toml", &package("part"));
    write("fixtures/nested/part/src/lib.rs", "");

    let project = read(&root.join("app").display().to_string()).unwrap();
    sync(&project, &Overrides::new()).unwrap();
    let metadata = |dir: PathBuf| {
        Command::new(cargo())
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(dir)
            .output()
            .unwrap()
    };
    let inner = metadata(project.copy_dir().join("fixtures/inner"));
    let nested = metadata(project.copy_dir().join("fixtures/nested"));
    let app = std::fs::read_to_string(project.copy_dir().join("app/Cargo.toml")).unwrap();
    std::fs::remove_dir_all(&root).ok();
    assert!(
        nested.status.success() && String::from_utf8_lossy(&nested.stdout).contains("\"part\""),
        "a nested workspace keeps its members: {}",
        String::from_utf8_lossy(&nested.stderr)
    );
    assert!(
        inner.status.success(),
        "{}",
        String::from_utf8_lossy(&inner.stderr)
    );
    assert!(
        !app.contains("[workspace]"),
        "a member stays a member: {app}"
    );
}

/// The package's `CARGO_PKG_*` come from its manifest, as cargo sets them for its tests.
#[test]
fn a_package_s_cargo_variables_are_read_with_it() {
    let root = std::env::temp_dir().join(format!("mutastic-cargo-env-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"env-read\"\nversion = \"2.0.1\"\nedition = \"2021\"\n\
             description = \"read\"\n",
    )
    .unwrap();
    std::fs::write(root.join("src/lib.rs"), "").unwrap();
    let project = read(&root.display().to_string()).unwrap();
    std::fs::remove_dir_all(&root).ok();
    let set = |name: &str| {
        project
            .ext
            .cargo_env
            .iter()
            .find(|(set, _)| set == name)
            .map(|(_, value)| value.clone())
    };
    assert_eq!(set("CARGO_PKG_NAME").as_deref(), Some("env-read"));
    assert_eq!(set("CARGO_PKG_VERSION_MAJOR").as_deref(), Some("2"));
    assert_eq!(set("CARGO_PKG_DESCRIPTION").as_deref(), Some("read"));
}

/// A source renamed or deleted since the last sync is gone from the copy, so the old file
/// isn't built beside the new; the copy's `Cargo.lock`, which Cargo writes there, stays.
#[test]
fn a_renamed_or_deleted_source_is_gone_from_the_copy() {
    let root = std::env::temp_dir().join(format!("mutastic-renamed-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write(
        "Cargo.toml",
        "[package]\nname = \"renamed\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write("src/lib.rs", "mod prices;\n");
    write("src/prices.rs", "");
    write("src/gone/mod.rs", "");

    let project = read(&root.display().to_string()).unwrap();
    sync(&project, &Overrides::new()).unwrap();
    let copy = project.copy_dir();
    std::fs::write(copy.join("Cargo.lock"), "# written by Cargo\n").unwrap();
    std::fs::rename(root.join("src/prices.rs"), root.join("src/pricing.rs")).unwrap();
    std::fs::remove_dir_all(root.join("src/gone")).unwrap();
    sync(&project, &Overrides::new()).unwrap();
    let has = |path: &str| copy.join(path).exists();
    let (renamed, old, gone, lock) = (
        has("src/pricing.rs"),
        has("src/prices.rs"),
        has("src/gone/mod.rs"),
        has("Cargo.lock"),
    );
    std::fs::remove_dir_all(&root).ok();
    assert!(
        renamed && !old,
        "the renamed source is there under its new name alone"
    );
    assert!(!gone, "a deleted source is gone");
    assert!(lock, "the copy's Cargo.lock stays");
}
