//! What cargo sets for a test binary it runs, which mutastic runs itself: the package's
//! `CARGO_PKG_*` variables, from `cargo metadata`, so a test that reads one at run time sees what
//! `cargo test` would give it. proptastic, for one, names a property by `CARGO_PKG_NAME`.
//!
//! `CARGO_MANIFEST_DIR` and `CARGO_MANIFEST_PATH` name the copy's package, so they're set where
//! the binary runs ([`crate::testrun`]). cargo sets `CARGO_CRATE_NAME` and `CARGO_BIN_NAME` only
//! while it compiles: a test binary `cargo test` runs doesn't see them, so neither is set here.

use serde_json::Value;

/// The package's variables, as cargo sets them when it runs one of its test binaries: a field the
/// manifest leaves out is set, empty.
pub fn of(package: &Value) -> Vec<(String, String)> {
    let text = |key: &str| package[key].as_str().unwrap_or_default().to_string();
    let version = text("version");
    let (major, minor, patch, pre) = parts(&version);
    let authors: Vec<&str> = package["authors"]
        .as_array()
        .map(|authors| authors.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    [
        ("CARGO_PKG_NAME", text("name")),
        ("CARGO_PKG_VERSION", version.clone()),
        ("CARGO_PKG_VERSION_MAJOR", major),
        ("CARGO_PKG_VERSION_MINOR", minor),
        ("CARGO_PKG_VERSION_PATCH", patch),
        ("CARGO_PKG_VERSION_PRE", pre),
        ("CARGO_PKG_AUTHORS", authors.join(":")),
        ("CARGO_PKG_DESCRIPTION", text("description")),
        ("CARGO_PKG_HOMEPAGE", text("homepage")),
        ("CARGO_PKG_REPOSITORY", text("repository")),
        ("CARGO_PKG_LICENSE", text("license")),
        ("CARGO_PKG_LICENSE_FILE", text("license_file")),
        ("CARGO_PKG_RUST_VERSION", text("rust_version")),
        ("CARGO_PKG_README", text("readme")),
    ]
    .into_iter()
    .map(|(name, value)| (name.to_string(), value))
    .collect()
}

/// A version's major, minor and patch numbers and its pre-release, `beta.1` in `1.2.3-beta.1`;
/// build metadata, after `+`, is no part of any.
fn parts(version: &str) -> (String, String, String, String) {
    let release = version.split('+').next().unwrap_or_default();
    let (numbers, pre) = release.split_once('-').unwrap_or((release, ""));
    let mut numbers = numbers.split('.').map(str::to_string);
    let mut next = || numbers.next().unwrap_or_default();
    (next(), next(), next(), pre.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// What `cargo test` gave a test of a package with this manifest, read from its environment.
    #[test]
    fn a_package_s_variables_are_cargo_test_s() {
        let package = json!({
            "name": "env-probe",
            "version": "1.2.3-beta.1+build.5",
            "authors": ["A <a@x>", "B"],
            "description": "d",
            "homepage": "h",
            "repository": null,
            "license": null,
            "license_file": "LICENSE.txt",
            "rust_version": "1.80",
            "readme": "README.md",
        });
        let set: Vec<(String, String)> = of(&package);
        let said: Vec<String> = set
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect();
        assert_eq!(
            said,
            [
                "CARGO_PKG_NAME=env-probe",
                "CARGO_PKG_VERSION=1.2.3-beta.1+build.5",
                "CARGO_PKG_VERSION_MAJOR=1",
                "CARGO_PKG_VERSION_MINOR=2",
                "CARGO_PKG_VERSION_PATCH=3",
                "CARGO_PKG_VERSION_PRE=beta.1",
                "CARGO_PKG_AUTHORS=A <a@x>:B",
                "CARGO_PKG_DESCRIPTION=d",
                "CARGO_PKG_HOMEPAGE=h",
                "CARGO_PKG_REPOSITORY=",
                "CARGO_PKG_LICENSE=",
                "CARGO_PKG_LICENSE_FILE=LICENSE.txt",
                "CARGO_PKG_RUST_VERSION=1.80",
                "CARGO_PKG_README=README.md",
            ]
        );
    }

    #[test]
    fn a_plain_version_has_no_pre_release() {
        let set = of(&json!({"name": "lists", "version": "0.1.0", "authors": []}));
        let named = |name: &str| set.iter().find(|(n, _)| n == name).unwrap().1.clone();
        assert_eq!(named("CARGO_PKG_VERSION_PATCH"), "0");
        assert_eq!(named("CARGO_PKG_VERSION_PRE"), "");
        assert_eq!(named("CARGO_PKG_AUTHORS"), "");
    }
}
