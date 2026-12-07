//! The workspace's crates and their targets, as `cargo metadata` lists them.
#![expect(
    clippy::disallowed_methods,
    reason = "runs the cargo that runs it, `CARGO`, for the workspace's metadata"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

/// A crate of the workspace: its name as code writes it, the crates of the workspace it depends
/// on, and the targets each compiled from a root file.
#[derive(Debug)]
pub struct Package {
    pub name: String,
    pub dependencies: Vec<String>,
    pub targets: Vec<Target>,
}

/// One compiled unit: the library, a binary, or a test crate under `tests/`.
#[derive(Debug, Clone)]
pub struct Target {
    pub kind: Kind,
    pub name: String,
    pub root: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Library,
    Binary,
    Test,
}

/// The name of the one test crate per package that may start processes, open connections and
/// wait: `tests/e2e/main.rs`.
pub const END_TO_END: &str = "e2e";

/// Reads the workspace at `root` with `cargo metadata`.
pub fn packages(root: &Path) -> Result<Vec<Package>, String> {
    let output = Command::new(std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into()))
        .args(["metadata", "--format-version=1", "--no-deps", "--locked"])
        .current_dir(root)
        .output()
        .map_err(|error| format!("cargo metadata didn't start: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned());
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cargo metadata's output isn't JSON: {error}"))?;
    Ok(from_metadata(&metadata))
}

/// The packages `cargo metadata` describes, each dependency on another of them by its code name.
pub fn from_metadata(metadata: &Value) -> Vec<Package> {
    let listed = metadata["packages"].as_array().cloned().unwrap_or_default();
    let names: Vec<String> = listed
        .iter()
        .map(|package| code_name(&package["name"]))
        .collect();
    listed
        .iter()
        .map(|package| Package {
            name: code_name(&package["name"]),
            dependencies: dependencies_among(package, &names),
            targets: targets(package),
        })
        .collect()
}

fn dependencies_among(package: &Value, workspace: &[String]) -> Vec<String> {
    let dependencies = package["dependencies"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    dependencies
        .iter()
        .map(|dependency| code_name(&dependency["name"]))
        .filter(|name| workspace.contains(name))
        .collect()
}

fn targets(package: &Value) -> Vec<Target> {
    let listed = package["targets"].as_array().cloned().unwrap_or_default();
    listed
        .iter()
        .filter_map(|target| {
            let kinds = target["kind"].as_array()?;
            let kind = kinds.iter().find_map(|kind| match kind.as_str()? {
                "lib" | "proc-macro" | "rlib" => Some(Kind::Library),
                "bin" => Some(Kind::Binary),
                "test" => Some(Kind::Test),
                _ => None,
            })?;
            Some(Target {
                kind,
                name: target["name"].as_str()?.to_owned(),
                root: PathBuf::from(target["src_path"].as_str()?),
            })
        })
        .collect()
}

/// A crate's name as code writes it: `proptastic-cli` is `proptastic_cli`.
fn code_name(name: &Value) -> String {
    name.as_str().unwrap_or_default().replace('-', "_")
}
