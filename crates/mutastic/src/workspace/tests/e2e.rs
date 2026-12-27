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

    let project = read_alone(&root.join("app"), &root);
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

/// A package that depends on one beside its workspace, `../shared`, finds it from the copy, which
/// is in another directory.
#[test]
fn a_package_beside_the_workspace_is_found_from_the_copy() {
    let root = std::env::temp_dir().join(format!("mutastic-outside-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let package = |name: &str, more: &str| {
        let dir = root.join(name);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        let manifest = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{more}"
        );
        std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
        std::fs::write(dir.join("src/lib.rs"), "").unwrap();
    };
    package("shared", "");
    package(
        "app",
        "[workspace]\n[dependencies]\nshared = { path = \"../shared\" }\n",
    );
    let project = read_alone(&root.join("app"), &root.join("app"));
    sync(&project, &Overrides::new()).unwrap();
    let metadata = Command::new(cargo())
        .args(["metadata", "--offline", "--format-version", "1"])
        .current_dir(project.copy_dir())
        .output()
        .unwrap();
    std::fs::remove_dir_all(&root).ok();
    assert!(
        metadata.status.success()
            && String::from_utf8_lossy(&metadata.stdout).contains("\"shared\""),
        "{}",
        String::from_utf8_lossy(&metadata.stderr)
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

    let project = read_alone(&root, &root);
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

/// A test or a build script may run one of the project's own scripts, which can be run in the copy
/// as in the project: also in a copy made before, and where its mode alone changed.
#[cfg(unix)]
#[test]
fn a_script_can_be_run_in_the_copy_as_in_the_project() {
    use std::os::unix::fs::PermissionsExt as _;
    let root = std::env::temp_dir().join(format!("mutastic-scripts-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"scripts\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    )
    .unwrap();
    std::fs::write(root.join("src/lib.rs"), "").unwrap();
    let script = root.join("make.sh");
    std::fs::write(&script, "#!/bin/sh\n").unwrap();

    let project = read_alone(&root, &root);
    let copied = project.copy_dir().join("make.sh");
    let mode = |path: &Path| {
        let there = std::fs::metadata(path).unwrap();
        there.permissions().mode() & 0o777
    };
    let run_by: Vec<u32> = [0o755, 0o444, 0o744]
        .into_iter()
        .map(|given| {
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(given)).unwrap();
            sync(&project, &Overrides::new()).unwrap();
            mode(&copied) & 0o111
        })
        .collect();
    let own = mode(&copied) & 0o200;
    let source = mode(&project.copy_dir().join("src/lib.rs")) & 0o111;
    std::fs::remove_dir_all(&root).ok();
    assert_eq!(run_by, [0o111, 0, 0o100]);
    assert_eq!(own, 0o200, "the copy's file can be written");
    assert_eq!(source, 0, "a source can't be run");
}

/// A Swift package's `.build` stays out of the copy, as Swift refuses a build that has moved;
/// a `.build` that isn't beside a `Package.swift` is copied like any other directory.
#[test]
fn a_swift_package_s_build_is_left_out_of_the_copy() {
    let root = std::env::temp_dir().join(format!("mutastic-swift-build-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let write = |path: &str, text: &str| {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    };
    write(
        "Cargo.toml",
        "[package]\nname = \"swiftbuild\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write("src/lib.rs", "");
    write("pkg/Package.swift", "// swift-tools-version:5.9\n");
    write("pkg/.build/x", "built at the workspace's path\n");
    write("other/.build/y", "not Swift's\n");

    let project = read_alone(&root, &root);
    sync(&project, &Overrides::new()).unwrap();
    let copy = project.copy_dir();
    let has = |path: &str| copy.join(path).exists();
    let (package, swift_build, other_build) = (
        has("pkg/Package.swift"),
        has("pkg/.build"),
        has("other/.build/y"),
    );
    std::fs::remove_dir_all(&root).ok();
    assert!(package, "the Swift package itself is copied");
    assert!(!swift_build, "the Swift package's build is left out");
    assert!(other_build, "a .build beside no Package.swift is copied");
}

/// A source that's a link is a file of the copy's, and so is each in a linked directory: a
/// mutant written there stays there. A link that leads nowhere, or round to itself, is left out.
#[cfg(unix)]
#[test]
fn what_links_lead_to_is_copied_as_files() {
    use std::os::unix::fs::symlink;
    let root = std::env::temp_dir().join(format!("mutastic-linked-{}", std::process::id()));
    std::fs::remove_dir_all(&root).ok();
    let at = |path: &str| root.join(path);
    for dir in ["app/src/one", "app/src/two", "beside/deep"] {
        std::fs::create_dir_all(at(dir)).unwrap();
    }
    std::fs::write(at("app/Cargo.toml"), "[package]\nname = \"app\"\n").unwrap();
    std::fs::write(at("app/src/lib.rs"), "mod fee;\nmod deep;\n").unwrap();
    std::fs::write(at("beside/fee.rs"), "theirs").unwrap();
    std::fs::write(at("beside/deep/mod.rs"), "theirs").unwrap();
    for (leads_to, link) in [
        (at("beside/fee.rs"), "app/src/fee.rs"),
        (at("beside/deep"), "app/src/deep"),
        (at("nowhere"), "app/src/gone.rs"),
        (at("app"), "app/src/round"),
        (at("app/src/two"), "app/src/one/two"),
        (at("app/src/one"), "app/src/two/one"),
    ] {
        symlink(leads_to, at(link)).unwrap();
    }
    let project = read_alone(&at("app"), &root);
    let mut overrides = Overrides::new();
    overrides.insert(PathBuf::from("src/fee.rs"), "mutated".to_owned());
    sync(&project, &overrides).unwrap();
    let copy = project.copy_dir();
    let read = |path: PathBuf| std::fs::read_to_string(path).unwrap();
    assert_eq!(read(copy.join("src/fee.rs")), "mutated");
    assert_eq!(read(copy.join("src/deep/mod.rs")), "theirs");
    assert_eq!(read(at("beside/fee.rs")), "theirs");
    assert!(!copy.join("src/fee.rs").is_symlink() && !copy.join("src/deep").is_symlink());
    assert!(!copy.join("src/gone.rs").exists() && !copy.join("src/round").exists());
    assert!(copy.join("src/one/two").is_dir() && !copy.join("src/one/two/one").exists());
    std::fs::remove_dir_all(&root).ok();
}
