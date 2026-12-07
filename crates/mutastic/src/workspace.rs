//! The project under test, read from `cargo metadata`, and mutastic's copy of it.
//!
//! The copy lives in `target/mutastic/copy`, beside its own target directory, so the user's
//! `target/` and its lock are never used and the copy stays warm from run to run. A file in the
//! copy is written only when its bytes change, because Cargo judges freshness by mtime.

#![expect(
    clippy::disallowed_methods,
    reason = "runs cargo metadata, with the Cargo that started mutastic"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;

use crate::failure::{Code, Failure};
use crate::rust_edition::Rust;

pub use mutastic_core::project::{shown, slashed};

/// The project under test, with the package as Cargo has it ([`crate::rust_model::Package`]).
pub type Project = mutastic_core::project::Project<Rust>;

/// What only Cargo's project has: the `cfg`s its last build had, and the package as Cargo names it.
pub trait CargoProject {
    /// Where the wrapper keeps the `cfg`s the package's last build in the copy had: in the build's
    /// directory, so it goes when the build does.
    fn cfg_record(&self) -> PathBuf;
    /// The package as `-p` names it to Cargo in the workspace at `workspace`.
    fn spec_at(&self, workspace: &Path) -> String;
    /// `cargo <words> -p <package> <after>`, as the person runs it from where they ran mutastic.
    fn cargo_command(&self, words: &str, after: &str) -> String;
}

impl CargoProject for Project {
    /// Where the wrapper keeps the `cfg`s the package's last build in the copy had: in the build's
    /// directory, so it goes when the build does.
    fn cfg_record(&self) -> PathBuf {
        self.build_dir()
            .join("mutastic-cfg")
            .join(format!("{}.txt", self.package))
    }

    /// The package as `-p` names it to Cargo in the workspace at `workspace` (the person's, or
    /// mutastic's copy): `path+file:///…/itoa#itoa@1.0.19`. Its name alone is ambiguous when a
    /// dependency pulls the same package from a registry, as itoa's and serde_json's dev-dependencies
    /// do, and Cargo then refuses to build.
    ///
    /// The directory is taken as Cargo will see it, the workspace as mutastic runs Cargo there,
    /// not resolved again: on Windows a temporary directory is `C:\Users\RUNNER~1\…`, and Cargo's URL
    /// keeps the short name its working directory has.
    fn spec_at(&self, workspace: &Path) -> String {
        // `join("")` would end the path with a separator, which Cargo's URL hasn't.
        let dir = if self.package_dir.as_os_str().is_empty() {
            workspace.to_path_buf()
        } else {
            workspace.join(&self.package_dir)
        };
        format!(
            "path+{}#{}@{}",
            file_url(&dir),
            self.package,
            self.ext.version
        )
    }

    /// `cargo <words> -p <package> <after>`, as the person runs it from where they ran mutastic:
    /// with the package's manifest when they named its directory, so it runs from there too. The
    /// package is named by its spec when its name alone is ambiguous.
    fn cargo_command(&self, words: &str, after: &str) -> String {
        let manifest = if self.given == "." {
            String::new()
        } else {
            let path = format!("{}/Cargo.toml", self.given.trim_end_matches('/'));
            let quoted = if path.contains([' ', '\'', '"']) {
                format!("\"{path}\"")
            } else {
                path
            };
            format!(" --manifest-path {quoted}")
        };
        let after = if after.is_empty() {
            String::new()
        } else {
            format!(" {after}")
        };
        let package = if name_is_ambiguous(self) {
            let spec = self.spec_at(&self.workspace);
            if spec.contains([' ', '\'', '"']) {
                format!("\"{spec}\"")
            } else {
                spec
            }
        } else {
            self.package.clone()
        };
        format!(
            "cargo {words}{manifest} -p {package}{}{after}",
            crate::build_args::cargo_ending()
        )
    }
}

/// Whether the person's `Cargo.lock` has another package of this one's name, so a command
/// they're shown names it by [`CargoProject::spec_at`] rather than by its name alone.
fn name_is_ambiguous(project: &Project) -> bool {
    let line = format!("name = \"{}\"", project.package);
    std::fs::read_to_string(project.workspace.join("Cargo.lock"))
        .is_ok_and(|lock| lock.lines().filter(|l| l.trim() == line).count() > 1)
}

/// `file:///home/me/itoa`, or `file:///C:/Users/me/itoa`: a directory as a URL, percent-encoding
/// what a URL's path can't hold as the `url` crate Cargo uses does, so Cargo's own URL for the
/// package is the same one.
fn file_url(dir: &Path) -> String {
    let shown = dir.display().to_string();
    let shown = shown
        .strip_prefix(r"\\?\")
        .unwrap_or(&shown)
        .replace('\\', "/");
    let mut url = String::from(if shown.starts_with('/') {
        "file://"
    } else {
        "file:///"
    });
    for byte in shown.bytes() {
        let escaped = !(0x21..0x7f).contains(&byte)
            || matches!(
                byte,
                b'"' | b'#' | b'<' | b'>' | b'`' | b'?' | b'{' | b'}' | b'%'
            );
        if escaped {
            let _ = std::fmt::Write::write_fmt(&mut url, format_args!("%{byte:02X}"));
        } else {
            url.push(char::from(byte));
        }
    }
    url
}

/// A target of the package: its name, whether it's the library, and its crate root.
#[derive(Clone, Debug)]
pub struct Target {
    pub name: String,
    pub lib: bool,
    pub root: PathBuf,
}

/// What `cargo metadata` says of the workspace that holds a directory: its root, its target
/// directory, and its packages.
pub struct Metadata {
    pub workspace: PathBuf,
    pub target: PathBuf,
    packages: Vec<Value>,
}

impl Metadata {
    /// Asks Cargo about the workspace that holds `dir`, a directory there is.
    pub fn read(dir: &str) -> Result<Metadata, Failure> {
        let output = Command::new(cargo())
            .args(["metadata", "--no-deps", "--format-version", "1"])
            .current_dir(dir)
            .output()
            .map_err(no_cargo)?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(Code::NoProject.with(format!(
                "{dir} isn't a Cargo project: {}",
                stderr.lines().last().unwrap_or_default()
            )));
        }
        let metadata: Value = serde_json::from_slice(&output.stdout)
            .map_err(|error| Code::Other.with(format!("couldn't read cargo metadata: {error}")))?;
        Ok(Metadata {
            workspace: PathBuf::from(metadata["workspace_root"].as_str().unwrap_or(dir)),
            target: PathBuf::from(metadata["target_directory"].as_str().unwrap_or("target")),
            packages: metadata["packages"].as_array().cloned().unwrap_or_default(),
        })
    }

    /// Each package's name and directory, the directory as the filesystem names it, in the
    /// directories' order.
    pub fn members(&self) -> Vec<(String, PathBuf)> {
        let mut members: Vec<(String, PathBuf)> = self
            .packages
            .iter()
            .map(|package| {
                let dir = manifest_dir(package);
                let real = std::fs::canonicalize(&dir).unwrap_or(dir);
                let name = package["name"].as_str().unwrap_or_default().to_string();
                (name, real)
            })
            .collect();
        members.sort_by(|a, b| a.1.cmp(&b.1));
        members
    }

    /// The directory of the package that holds `here`, as Cargo finds it: the package's own
    /// directory or the nearest above it. `here` is as the filesystem names it.
    pub fn enclosing(&self, here: &Path) -> Option<PathBuf> {
        self.members()
            .into_iter()
            .map(|(_, dir)| dir)
            .filter(|dir| here.starts_with(dir))
            .max_by_key(|dir| dir.components().count())
    }

    /// The package `here` runs: the one that holds it, or the workspace's only one.
    fn package(&self, here: &Path) -> Option<&Value> {
        let enclosing = self.enclosing(here);
        self.packages
            .iter()
            .find(|package| {
                let dir = manifest_dir(package);
                enclosing.is_some() && std::fs::canonicalize(dir).ok() == enclosing
            })
            .or_else(|| (self.packages.len() == 1).then(|| &self.packages[0]))
    }
}

/// The directory of a package's `Cargo.toml`, as `cargo metadata` gives it.
fn manifest_dir(package: &Value) -> PathBuf {
    PathBuf::from(package["manifest_path"].as_str().unwrap_or_default())
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default()
}

/// Why Cargo didn't start: there's none where mutastic looked, the `CARGO` variable or the PATH,
/// or something else, said as the system says it.
fn no_cargo(error: std::io::Error) -> Failure {
    if error.kind() != std::io::ErrorKind::NotFound {
        return Code::NoCargo.with(format!("couldn't run {}: {error}", cargo()));
    }
    let message = match std::env::var("CARGO") {
        Ok(set) => format!(
            "CARGO is {set}, and there's no cargo there.\n\
             mutastic runs the cargo CARGO names. Point it at one, or unset it to use the cargo on \
             the PATH:\n  unset CARGO"
        ),
        Err(_) => "there's no cargo on the PATH, and mutastic reads a Rust package with it.\n\
                   Install Rust from https://rustup.rs, or add the directory that holds cargo to \
                   the PATH. To check it's found:\n  cargo --version"
            .to_string(),
    };
    Code::NoCargo.with(message)
}

/// Reads the package in `dir`: the one that holds it, or the only package of the workspace there.
/// The package `cargo metadata` gives for a directory, as the core's run reads it.
impl mutastic_core::parts::ProjectReader<Rust> for Rust {
    fn read(&self, dir: &str) -> Result<Project, Failure> {
        read(dir)
    }
}

pub fn read(dir: &str) -> Result<Project, Failure> {
    if !Path::new(dir).is_dir() {
        return Err(Code::NoDirectory.with(format!("there's no directory {dir}")));
    }
    let metadata = Metadata::read(dir)?;
    let here = std::fs::canonicalize(dir)
        .map_err(|error| crate::failure::disk(format!("{dir}: {error}")))?;
    let package = metadata.package(&here).cloned().ok_or_else(|| {
        crate::locate::not_a_package(dir, &here, &metadata, &crate::locate::Line::new("run", &[]))
    })?;
    let Metadata {
        workspace,
        target,
        packages,
    } = metadata;
    let workspace_real = std::fs::canonicalize(&workspace).unwrap_or(workspace.clone());
    let relative = |path: &Path| {
        let real = std::fs::canonicalize(path).unwrap_or(path.to_path_buf());
        real.strip_prefix(&workspace_real)
            .map(Path::to_path_buf)
            .unwrap_or(real)
    };
    let mut roots = Vec::new();
    let mut targets = Vec::new();
    let mut crate_name = String::new();
    for target in package["targets"].as_array().cloned().unwrap_or_default() {
        let kinds: Vec<&str> = target["kind"]
            .as_array()
            .map(|kinds| kinds.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if kinds.contains(&"proc-macro") {
            return Err(Code::ProcMacro.with(format!(
                "{} is a proc-macro crate, which mutastic can't mutate yet",
                package["name"].as_str().unwrap_or_default()
            )));
        }
        let is_lib = kinds.iter().any(|kind| kind.ends_with("lib"));
        targets.push(Target {
            name: target["name"].as_str().unwrap_or_default().to_string(),
            lib: is_lib,
            root: relative(Path::new(target["src_path"].as_str().unwrap_or_default())),
        });
        if is_lib || kinds.contains(&"bin") {
            let src = PathBuf::from(target["src_path"].as_str().unwrap_or_default());
            roots.push(relative(&src));
            if is_lib || crate_name.is_empty() {
                crate_name = target["name"]
                    .as_str()
                    .unwrap_or_default()
                    .replace('-', "_");
            }
        }
    }
    let members = packages
        .iter()
        .map(|member| relative(&manifest_dir(member)))
        .collect();
    Ok(Project {
        given: dir.to_string(),
        package_dir: relative(&manifest_dir(&package)),
        workspace: workspace_real,
        target,
        package: package["name"].as_str().unwrap_or_default().to_string(),
        roots,
        ext: crate::rust_model::Package {
            version: package["version"].as_str().unwrap_or_default().to_string(),
            targets,
            crate_name,
            edition: package["edition"].as_str().unwrap_or("2021").to_string(),
            features: crate::build_args::features(
                &package["features"],
                package["name"].as_str().unwrap_or_default(),
            ),
            members,
            properties: crate::properties::used(&package["dependencies"]),
            cargo_env: crate::cargo_env::of(&package),
        },
    })
}

pub fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

/// Files whose copy has other text than the original: the rewritten sources.
pub type Overrides = std::collections::BTreeMap<PathBuf, String>;

/// Where proptest saves a failing case, beside the test's source.
pub const PROPTEST_SAVED: &str = "proptest-regressions";

/// Brings the copy up to date with the workspace, writing only what changed, with `overrides` in
/// place of the originals.
pub fn sync(project: &Project, overrides: &Overrides) -> Result<(), Failure> {
    // Held from the first write to the copy, by the core's lock: a run took it already, and
    // anything else that builds here takes it now.
    mutastic_core::work_lock::hold(&project.mutastic_dir(), "package")?;
    let copy = project.copy_dir();
    let mut kept = std::collections::BTreeSet::new();
    copy_tree(
        &project.workspace,
        &copy,
        Path::new(""),
        project,
        overrides,
        &mut kept,
    )
    .map_err(|error| crate::failure::disk(format!("couldn't copy the workspace: {error}")))?;
    remove_stale(&copy, Path::new(""), &kept).ok();
    // The copy is its own workspace root, so Cargo doesn't look above it.
    let manifest = copy.join("Cargo.toml");
    let text = std::fs::read_to_string(&manifest).unwrap_or_default();
    if !text.lines().any(|line| line.trim() == "[workspace]") {
        write_if_changed(&manifest, &format!("{text}\n[workspace]\n")).map_err(|error| {
            crate::failure::disk(format!("couldn't write {}: {error}", manifest.display()))
        })?;
    }
    stand_alone(&copy, project, &kept).map_err(|error| {
        crate::failure::disk(format!("couldn't write in {}: {error}", copy.display()))
    })
}

/// Gives each package in the copy that the workspace excludes an empty `[workspace]`, as the copy's
/// root has: in the workspace it stands alone, but Cargo, finding a workspace that excludes a
/// package, looks further up, and above the copy is the workspace itself, which doesn't exclude
/// its copy. A crate's tests that run Cargo on a fixture of its own then fail in the copy, and only
/// there. A package of a workspace nested in it is left alone: Cargo finds that workspace first.
fn stand_alone(
    copy: &Path,
    project: &Project,
    kept: &std::collections::BTreeSet<PathBuf>,
) -> std::io::Result<()> {
    let mut manifests = Vec::new();
    for manifest in kept {
        let dir = match manifest.parent() {
            Some(dir) if manifest.ends_with("Cargo.toml") && !dir.as_os_str().is_empty() => dir,
            _ => continue,
        };
        let text = std::fs::read_to_string(copy.join(manifest))?;
        manifests.push((dir.to_path_buf(), text));
    }
    let has = |text: &str, table: &str| text.lines().any(|line| line.trim() == table);
    let workspaces: std::collections::BTreeSet<&Path> = manifests
        .iter()
        .filter(|(_, text)| has(text, "[workspace]"))
        .map(|(dir, _)| dir.as_path())
        .collect();
    for (dir, text) in &manifests {
        let nested = dir
            .ancestors()
            .skip(1)
            .any(|above| workspaces.contains(above));
        let excluded = !project.ext.members.contains(dir) && !nested;
        if excluded && has(text, "[package]") && !has(text, "[workspace]") {
            let file = copy.join(dir).join("Cargo.toml");
            write_if_changed(&file, &format!("{text}\n[workspace]\n"))?;
        }
    }
    Ok(())
}

fn copy_tree(
    from: &Path,
    to: &Path,
    relative: &Path,
    project: &Project,
    overrides: &Overrides,
    kept: &mut std::collections::BTreeSet<PathBuf>,
) -> std::io::Result<()> {
    std::fs::create_dir_all(to.join(relative))?;
    for entry in std::fs::read_dir(from.join(relative))? {
        let entry = entry?;
        let name = entry.file_name();
        let path = relative.join(&name);
        let source = from.join(&path);
        let top_target = name == "target" && relative.as_os_str().is_empty();
        // proptest's saved cases: its runs in the copy neither replay nor write them, so a case
        // one of mutastic's runs found can't decide the next.
        let saved_cases = name == PROPTEST_SAVED;
        if name == ".git" || source == project.target || top_target || saved_cases {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_tree(from, to, &path, project, overrides, kept)?;
        } else if kind.is_file() {
            kept.insert(path.clone());
            let bytes = match overrides.get(&path) {
                Some(text) => text.as_bytes().to_vec(),
                None => std::fs::read(&source)?,
            };
            let destination = to.join(&path);
            if std::fs::read(&destination).ok().as_deref() != Some(&bytes[..]) {
                std::fs::write(&destination, &bytes)?;
            }
        }
    }
    Ok(())
}

fn remove_stale(
    copy: &Path,
    relative: &Path,
    kept: &std::collections::BTreeSet<PathBuf>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(copy.join(relative))? {
        let entry = entry?;
        let path = relative.join(entry.file_name());
        if entry.file_name() == PROPTEST_SAVED {
            std::fs::remove_dir_all(copy.join(&path))?;
        } else if entry.file_type()?.is_dir() {
            remove_stale(copy, &path, kept)?;
        } else if !kept.contains(&path) && path != Path::new("Cargo.lock") {
            std::fs::remove_file(copy.join(&path))?;
        }
    }
    Ok(())
}

pub fn write_if_changed(path: &Path, text: &str) -> std::io::Result<()> {
    if std::fs::read_to_string(path).ok().as_deref() != Some(text) {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(path, text)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The package at `dir`, with its copy under `root`'s own `target`. A `CARGO_TARGET_DIR` the
    /// tests run under would put every test's copy in one directory, where one test's sync removes
    /// the files of another's; a run of mutastic takes the target's lock first, which these don't.
    fn read_alone(dir: &Path, root: &Path) -> Project {
        let mut project = read(&dir.display().to_string()).unwrap();
        project.target = root.join("target");
        project
    }

    /// The directory in a package's spec, as the `url` crate Cargo uses writes it: what a URL's
    /// path can't hold percent-encoded, and a Windows path from its drive.
    #[test]
    fn a_directory_is_a_url_as_cargo_writes_it() {
        assert_eq!(
            file_url(Path::new("/home/me/My Projects/a#b%{c}")),
            "file:///home/me/My%20Projects/a%23b%25%7Bc%7D"
        );
        assert_eq!(
            file_url(Path::new(r"\\?\C:\Users\me\itoa")),
            "file:///C:/Users/me/itoa"
        );
        assert_eq!(file_url(Path::new("/srv/café")), "file:///srv/caf%C3%A9");
    }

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
}
