//! Whether the build mutastic makes with the mutants in is incremental: Cargo's `CARGO_INCREMENTAL`
//! for it. On unless `MUTASTIC_INCREMENTAL` says otherwise, so the next run's build is quick; off
//! when the rustc wrapper Cargo runs refuses it, as sccache does, which would fail every build.
//!
//! sccache exits on any compile, `rustc -vV` included, while `CARGO_INCREMENTAL` (or
//! `CARGO_BUILD_INCREMENTAL`) is `1`, unless `SCCACHE_ALLOW_INCREMENTAL` is `1` or `cache`. cachepot,
//! its fork, leaves an incremental compile uncached instead, and other wrappers don't look at it.
//! The `RUSTC_WORKSPACE_WRAPPER` is never the user's: mutastic is it, in place of theirs.

use std::path::{Path, PathBuf};

use crate::workspace::Project;

/// `CARGO_INCREMENTAL` for the mutants' build, and the wrapper that turned it off, if one did.
#[derive(Debug, PartialEq, Eq)]
pub struct Incremental {
    /// `MUTASTIC_INCREMENTAL`'s value when it's set; else `1`, or `0` when a wrapper refuses it.
    pub value: String,
    /// The wrapper that turned it off, if one did.
    pub refused_by: Option<Refusing>,
}

/// A wrapper that refuses incremental compilation: its name, and the setting that made it Cargo's.
#[derive(Debug, PartialEq, Eq)]
pub struct Refusing {
    /// `sccache`.
    pub tool: &'static str,
    /// `RUSTC_WRAPPER`, `CARGO_BUILD_RUSTC_WRAPPER` or `build.rustc-wrapper`.
    pub setting: &'static str,
}

impl Incremental {
    /// Said once the run is done, on stderr: why the build wasn't incremental, and how to choose.
    pub fn note(&self) -> Option<String> {
        let refusing = self.refused_by.as_ref()?;
        Some(format!(
            "note: the mutants were built without incremental compilation, which {}, the {}, \
             refuses: set MUTASTIC_INCREMENTAL to choose",
            refusing.tool, refusing.setting
        ))
    }
}

/// The choice for the build of `project`'s copy, which Cargo runs in the copy's directory, with
/// the environment it has: under `cargo llvm-cov show-env`, the user's own wrapper.
pub fn of(project: &Project) -> Incremental {
    decide(&crate::instrumented::var, &project.copy_dir())
}

/// The choice for a build Cargo runs in `dir`, with the environment `var` reads.
pub fn decide(var: &dyn Fn(&str) -> Option<String>, dir: &Path) -> Incremental {
    if let Some(chosen) = var("MUTASTIC_INCREMENTAL") {
        return Incremental {
            value: chosen,
            refused_by: None,
        };
    }
    let refused_by = wrapper(var, dir).and_then(|(wrapper, setting)| {
        refusing(&wrapper, var).map(|tool| Refusing { tool, setting })
    });
    Incremental {
        value: if refused_by.is_some() { "0" } else { "1" }.to_string(),
        refused_by,
    }
}

/// The wrapper that refuses incremental compilation, by its file's name: sccache, unless it's
/// told to allow it.
fn refusing(wrapper: &str, var: &dyn Fn(&str) -> Option<String>) -> Option<&'static str> {
    let file = wrapper.rsplit(['/', '\\']).next().unwrap_or(wrapper);
    let stem = file.len().saturating_sub(4);
    let name = file
        .get(stem..)
        .filter(|extension| extension.eq_ignore_ascii_case(".exe"))
        .map_or(file, |_| &file[..stem]);
    let allowed = matches!(
        var("SCCACHE_ALLOW_INCREMENTAL").as_deref(),
        Some("1" | "cache")
    );
    (name.eq_ignore_ascii_case("sccache") && !allowed).then_some("sccache")
}

/// The rustc wrapper Cargo runs in `dir`, and the setting that names it, as Cargo resolves it:
/// `RUSTC_WRAPPER`, then `CARGO_BUILD_RUSTC_WRAPPER`, then `build.rustc-wrapper` in the nearest
/// config file that sets it, from `dir` up, then Cargo's home's. One set empty is none.
fn wrapper(var: &dyn Fn(&str) -> Option<String>, dir: &Path) -> Option<(String, &'static str)> {
    let given = ["RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER"]
        .into_iter()
        .find_map(|name| var(name).map(|value| (value, name)));
    let (value, setting) = given.or_else(|| {
        config_files(var, dir)
            .iter()
            .find_map(|file| rustc_wrapper(&std::fs::read_to_string(file).ok()?))
            .map(|value| (value, "build.rustc-wrapper"))
    })?;
    (!value.is_empty()).then_some((value, setting))
}

/// Cargo's config files for a build in `dir`, nearest first: `.cargo/config` or
/// `.cargo/config.toml` in `dir` and each directory above it (Cargo takes the one without the
/// extension when both are there), then Cargo's home's, unless one of those was it.
fn config_files(var: &dyn Fn(&str) -> Option<String>, dir: &Path) -> Vec<PathBuf> {
    let in_dir = |cargo: &Path| {
        ["config", "config.toml"]
            .into_iter()
            .map(|name| cargo.join(name))
            .find(|file| file.is_file())
    };
    let cargo_dirs: Vec<PathBuf> = dir.ancestors().map(|above| above.join(".cargo")).collect();
    let home = var("CARGO_HOME").map(PathBuf::from).or_else(|| {
        var("HOME")
            .or_else(|| var("USERPROFILE"))
            .map(|home| Path::new(&home).join(".cargo"))
    });
    let home = home.filter(|home| !cargo_dirs.contains(home));
    cargo_dirs
        .iter()
        .chain(home.as_ref())
        .filter_map(|cargo| in_dir(cargo))
        .collect()
}

/// `build.rustc-wrapper` in a config file's text: under `[build]`, or dotted at the top.
fn rustc_wrapper(text: &str) -> Option<String> {
    let mut table = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix('[') {
            table = bare(header.split(']').next().unwrap_or_default());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = bare(key);
        let full = if table.is_empty() {
            key
        } else {
            format!("{table}.{key}")
        };
        if full == "build.rustc-wrapper" {
            return string(value.trim());
        }
    }
    None
}

/// A key without its quotes or the spaces around its dots: `build.rustc-wrapper`.
fn bare(key: &str) -> String {
    key.split('.')
        .map(|part| part.trim().trim_matches(['"', '\'']))
        .collect::<Vec<_>>()
        .join(".")
}

/// A TOML string's text: a literal one's as it is, a basic one's with `\\` as one backslash.
fn string(value: &str) -> Option<String> {
    let quote = value
        .chars()
        .next()
        .filter(|first| matches!(first, '"' | '\''))?;
    let rest = &value[1..];
    let text = &rest[..rest.find(quote)?];
    Some(if quote == '"' {
        text.replace("\\\\", "\\")
    } else {
        text.to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// A directory of its own for `label`, empty, with no config file above it that the test
    /// doesn't write: Cargo's home is in it.
    fn place(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "mutastic-incremental-{label}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home")).unwrap();
        dir
    }

    fn write(file: PathBuf, text: &str) {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }

    /// The choice in `dir`, with only the variables given set, and Cargo's home in `place`.
    fn decided(place: &Path, dir: &Path, vars: &[(&str, &str)]) -> Incremental {
        let mut set: BTreeMap<String, String> = vars
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        set.entry("CARGO_HOME".into())
            .or_insert_with(|| place.join("home").display().to_string());
        decide(&|name| set.get(name).cloned(), dir)
    }

    fn off_by(setting: &'static str) -> Incremental {
        Incremental {
            value: "0".into(),
            refused_by: Some(Refusing {
                tool: "sccache",
                setting,
            }),
        }
    }

    fn on() -> Incremental {
        Incremental {
            value: "1".into(),
            refused_by: None,
        }
    }

    #[test]
    fn sccache_as_the_wrapper_turns_it_off_by_any_path() {
        let place = place("names");
        for wrapper in [
            "sccache",
            "/opt/homebrew/bin/sccache",
            r"C:\tools\SCCACHE.EXE",
        ] {
            assert_eq!(
                decided(&place, &place, &[("RUSTC_WRAPPER", wrapper)]),
                off_by("RUSTC_WRAPPER"),
                "{wrapper}"
            );
        }
        assert_eq!(
            decided(&place, &place, &[("CARGO_BUILD_RUSTC_WRAPPER", "sccache")]),
            off_by("CARGO_BUILD_RUSTC_WRAPPER")
        );
        for other in ["cachepot", "/usr/bin/sccache-dist", "my-sccache", ""] {
            assert_eq!(
                decided(&place, &place, &[("RUSTC_WRAPPER", other)]),
                on(),
                "{other}"
            );
        }
        assert_eq!(decided(&place, &place, &[]), on());
    }

    #[test]
    fn what_the_user_chose_wins() {
        let place = place("chosen");
        for chosen in ["0", "1"] {
            let vars = [
                ("RUSTC_WRAPPER", "sccache"),
                ("MUTASTIC_INCREMENTAL", chosen),
            ];
            let decided = decided(&place, &place, &vars);
            assert_eq!(decided.value, chosen);
            assert_eq!(decided.note(), None);
        }
        for allowed in ["1", "cache"] {
            let vars = [
                ("RUSTC_WRAPPER", "sccache"),
                ("SCCACHE_ALLOW_INCREMENTAL", allowed),
            ];
            assert_eq!(decided(&place, &place, &vars), on(), "{allowed}");
        }
        let vars = [
            ("RUSTC_WRAPPER", "sccache"),
            ("SCCACHE_ALLOW_INCREMENTAL", "0"),
        ];
        assert_eq!(decided(&place, &place, &vars), off_by("RUSTC_WRAPPER"));
    }

    #[test]
    fn a_config_file_is_read_as_cargo_reads_it() {
        let place = place("config");
        let package = place.join("work/package");
        std::fs::create_dir_all(&package).unwrap();
        assert_eq!(decided(&place, &package, &[]), on());

        write(
            place.join("home/config.toml"),
            "[build]\nrustc-wrapper = \"/opt/sccache/bin/sccache\"  # cached\n",
        );
        assert_eq!(
            decided(&place, &package, &[]),
            off_by("build.rustc-wrapper")
        );

        // The nearer file wins, dotted or under its table, and an empty one is no wrapper.
        write(
            place.join("work/.cargo/config.toml"),
            "[target.x86_64-unknown-linux-gnu]\nlinker = \"clang\"\n\n[build]\njobs = 2\n\
             rustc-wrapper = ''\n",
        );
        assert_eq!(decided(&place, &package, &[]), on());
        write(
            package.join(".cargo/config.toml"),
            "build.rustc-wrapper = 'sccache'\n",
        );
        assert_eq!(
            decided(&place, &package, &[]),
            off_by("build.rustc-wrapper")
        );

        // `config` without the extension is the one Cargo takes when both are there.
        write(
            package.join(".cargo/config"),
            "[build]\n\"rustc-wrapper\" = \"C:\\\\tools\\\\other.exe\"\n",
        );
        assert_eq!(decided(&place, &package, &[]), on());

        // The variables come before every file, an empty one too.
        std::fs::remove_file(package.join(".cargo/config")).unwrap();
        assert_eq!(decided(&place, &package, &[("RUSTC_WRAPPER", "")]), on());
        assert_eq!(
            decided(&place, &package, &[("CARGO_BUILD_RUSTC_WRAPPER", "other")]),
            on()
        );
    }

    #[test]
    fn the_note_says_why_and_how_to_choose() {
        assert_eq!(on().note(), None);
        assert_eq!(
            off_by("RUSTC_WRAPPER").note().unwrap(),
            "note: the mutants were built without incremental compilation, which sccache, the \
             RUSTC_WRAPPER, refuses: set MUTASTIC_INCREMENTAL to choose"
        );
    }
}
