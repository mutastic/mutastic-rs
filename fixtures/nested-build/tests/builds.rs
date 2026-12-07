//! The test that runs a build of its own, of a crate that depends on this one by path.

use std::path::Path;
use std::process::Command;

#[test]
fn a_crate_that_uses_it_builds() {
    let user = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/user/Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args(["build", "--offline", "--manifest-path"])
        .arg(&user)
        .arg("--target-dir")
        .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join("user"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn larger_is_the_larger() {
    assert_eq!(nested_build::larger(3, 2), 3);
    assert_eq!(nested_build::larger(2, 3), 3);
    assert_eq!(nested_build::larger(2, 2), 2);
}

#[test]
fn any_is_whether_there_are_any() {
    assert!(nested_build::any(&[1]));
    assert!(!nested_build::any(&[]));
}
