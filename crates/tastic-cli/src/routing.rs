//! Which edition of a tool reads a directory, by its build files: each edition names its own
//! ([`Builds`]), and the directory's own build decides, or the nearest one above it. A directory
//! with the builds of more than one edition is a question only the person can answer, with
//! `--edition` ([`chosen`]), and the error says how.

use std::path::{Path, PathBuf};

use crate::failure::{self, Failure};
use crate::mistyped::listed;

/// An edition's builds: the files that make a directory its project, and the endings of a
/// directory's name that do, each in the order one is named when a directory has several.
pub struct Builds {
    /// As `--edition` takes it: `rust`.
    pub edition: &'static str,
    /// `Cargo.toml`; or `pom.xml`, `build.gradle.kts`…
    pub files: &'static [&'static str],
    /// `.xcworkspace`, `.xcodeproj`: a directory whose name ends so, and is longer.
    pub dirs: &'static [&'static str],
}

/// Where a command goes, and why.
#[derive(Debug, PartialEq, Eq)]
pub struct Route {
    /// The edition, as `--edition` takes it.
    pub edition: &'static str,
    /// The directory whose build decided.
    pub project: PathBuf,
    /// The kind of build that decided: one of its edition's [`Builds`], `Cargo.toml` or
    /// `.xcodeproj`.
    pub build: &'static str,
}

/// The build of `builds` in `dir`, if there is one: its kind, one of the edition's files or
/// endings, and its name, `Package.swift` or `Shop.xcodeproj`. A file comes before a directory;
/// among directories, the first ending named, then the first name in order.
pub fn build_in(dir: &Path, builds: &Builds) -> Option<(&'static str, String)> {
    if let Some(file) = builds
        .files
        .iter()
        .copied()
        .find(|name| dir.join(name).is_file())
    {
        return Some((file, file.to_string()));
    }
    if builds.dirs.is_empty() {
        return None;
    }
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    builds.dirs.iter().find_map(|&kind| {
        names
            .iter()
            .find(|name| name.len() > kind.len() && name.ends_with(kind))
            .map(|name| (kind, name.clone()))
    })
}

/// `--edition=rust or --edition=java`, for the editions given, in their order.
fn choose_among(editions: &[&str]) -> String {
    let named: Vec<String> = editions
        .iter()
        .map(|edition| format!("--edition={edition}"))
        .collect();
    let named: Vec<&str> = named.iter().map(String::as_str).collect();
    listed(&named)
}

/// Which of `editions` reads `dir`: its own build's, or the nearest one above it. `None` with no
/// build anywhere above, for the tool to decide. Two editions' builds in one directory is an
/// error that names them, and the `--edition` to choose with.
pub fn route(dir: &Path, editions: &[Builds]) -> Result<Option<Route>, Failure> {
    let start = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    for here in start.ancestors() {
        let found: Vec<(&'static str, &'static str, String)> = editions
            .iter()
            .filter_map(|builds| {
                build_in(here, builds).map(|(kind, name)| (builds.edition, kind, name))
            })
            .collect();
        let named: Vec<&str> = found.iter().map(|(edition, ..)| *edition).collect();
        let (edition, build) = match found.as_slice() {
            [] => continue,
            [(edition, build, _)] => (*edition, *build),
            [(_, _, first), (_, _, second)] => {
                return Err(Failure::new(
                    failure::BOTH_EDITIONS,
                    format!(
                        "{} has both {first} and {second}, so either edition could read it: say \
                         which with {}",
                        here.display(),
                        choose_among(&named)
                    ),
                ))
            }
            _ => {
                let names: Vec<&str> = found.iter().map(|(_, _, name)| name.as_str()).collect();
                let (last, rest) = names.split_last().unwrap_or((&"", &[]));
                return Err(Failure::new(
                    failure::BOTH_EDITIONS,
                    format!(
                        "{} has {} and {last}, so any of {} editions could read it: say which \
                         with {}",
                        here.display(),
                        rest.join(", "),
                        found.len(),
                        choose_among(&named)
                    ),
                ));
            }
        };
        return Ok(Some(Route {
            edition,
            project: here.to_path_buf(),
            build,
        }));
    }
    Ok(None)
}

/// `--edition=<edition>`, if given, as one of `editions` names it, and the arguments without it,
/// which is how the edition chosen receives them.
pub fn chosen(
    args: &[String],
    editions: &[Builds],
) -> Result<(Option<&'static str>, Vec<String>), Failure> {
    let mut names: Vec<&'static str> = editions.iter().map(|builds| builds.edition).collect();
    names.sort_unstable();
    let mut edition = None;
    let mut rest = Vec::with_capacity(args.len());
    for arg in args {
        match arg.strip_prefix("--edition=") {
            Some(name) => {
                edition = Some(
                    names
                        .iter()
                        .copied()
                        .find(|known| *known == name)
                        .ok_or_else(|| {
                            Failure::new(
                                failure::OPTION_VALUE,
                                format!("--edition: {name} isn't one of {}", listed(&names)),
                            )
                        })?,
                )
            }
            None if arg == "--edition" => {
                let each: Vec<String> = names
                    .iter()
                    .map(|name| format!("--edition={name}"))
                    .collect();
                let each: Vec<&str> = each.iter().map(String::as_str).collect();
                return Err(Failure::new(
                    failure::OPTION_VALUE,
                    format!("--edition needs a value: {}", listed(&each)),
                ));
            }
            None => rest.push(arg.clone()),
        }
    }
    Ok((edition, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EDITIONS: &[Builds] = &[
        Builds {
            edition: "rust",
            files: &["Cargo.toml"],
            dirs: &[],
        },
        Builds {
            edition: "java",
            files: &["pom.xml", "build.gradle.kts"],
            dirs: &[],
        },
        Builds {
            edition: "swift",
            files: &["Package.swift"],
            dirs: &[".xcworkspace", ".xcodeproj"],
        },
    ];

    static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// A directory tree with the given files, each empty; a name ending `/` is a directory.
    fn tree(files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "tastic-routing-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for file in files {
            let path = dir.join(file);
            if file.ends_with('/') {
                std::fs::create_dir_all(path).unwrap();
            } else {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, "").unwrap();
            }
        }
        std::fs::canonicalize(dir).unwrap()
    }

    #[test]
    fn the_nearest_build_decides() {
        let dir = tree(&["pom.xml", "native/Cargo.toml", "native/src/lib.rs"]);
        let at = |relative: &str| route(&dir.join(relative), EDITIONS).unwrap().unwrap();
        assert_eq!(
            at(""),
            Route {
                edition: "java",
                project: dir.clone(),
                build: "pom.xml"
            }
        );
        assert_eq!(
            at("native/src"),
            Route {
                edition: "rust",
                project: dir.join("native"),
                build: "Cargo.toml"
            }
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn a_directory_ending_so_is_a_build() {
        let dir = tree(&["Shop.xcodeproj/", "App.xcworkspace/", ".xcodeproj/"]);
        let swift = &EDITIONS[2];
        assert_eq!(
            build_in(&dir, swift),
            Some((".xcworkspace", "App.xcworkspace".to_string()))
        );
        std::fs::write(dir.join("Package.swift"), "").unwrap();
        assert_eq!(
            build_in(&dir, swift),
            Some(("Package.swift", "Package.swift".to_string()))
        );
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn two_editions_in_one_directory_are_the_persons_to_choose() {
        let dir = tree(&["Cargo.toml", "pom.xml"]);
        let error = route(&dir, EDITIONS).unwrap_err();
        assert_eq!(error.code, failure::BOTH_EDITIONS);
        assert!(error.message.ends_with(
            "has both Cargo.toml and pom.xml, so either edition could read it: say which with \
             --edition=rust or --edition=java"
        ));
        std::fs::write(dir.join("Package.swift"), "").unwrap();
        let error = route(&dir, EDITIONS).unwrap_err().message;
        assert!(error.ends_with(
            "has Cargo.toml, pom.xml and Package.swift, so any of 3 editions could read it: say \
             which with --edition=rust, --edition=java or --edition=swift"
        ));
        std::fs::remove_dir_all(dir).ok();
    }

    #[test]
    fn no_build_anywhere_is_the_tools_to_answer() {
        // The filesystem's root has no build file on any machine CI runs on.
        assert_eq!(route(Path::new("/"), EDITIONS).unwrap(), None);
    }

    #[test]
    fn the_edition_option_is_taken_out_and_checked() {
        let args: Vec<String> = ["run", "--edition=java", "x"].map(String::from).to_vec();
        assert_eq!(
            chosen(&args, EDITIONS).unwrap(),
            (Some("java"), vec!["run".to_string(), "x".to_string()])
        );
        let refused = |arg: &str| chosen(&[arg.to_string()], EDITIONS).unwrap_err().message;
        assert_eq!(
            refused("--edition=go"),
            "--edition: go isn't one of java, rust or swift"
        );
        assert_eq!(
            refused("--edition"),
            "--edition needs a value: --edition=java, --edition=rust or --edition=swift"
        );
    }
}
