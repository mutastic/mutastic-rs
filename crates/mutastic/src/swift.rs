//! The Swift edition, for a SwiftPM package or an Xcode project: the one `MUTASTIC_SWIFT_ENGINE`
//! names, or else one installed where releases are kept, `~/.mutastic/swift-<version>/` with its
//! command at `mutastic-swift` (as its `just install` and its release archives lay it out), which
//! is handed the command unchanged, as [`java`] hands the Java edition its. With neither, a Swift
//! project is refused with what to do instead: the Swift edition isn't released yet.
//!
//! Of those installed, the newest of this mutastic's major and minor version runs, as the editions
//! release each minor together; with none of it, the newest installed.
//!
//! [`java`]: crate::java

#![expect(clippy::disallowed_methods, reason = "starts the Swift edition")]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::edition::Route;
use crate::failure::{Code, Failure};

/// The release the Swift edition is planned for.
pub const PLANNED: &str = "1.5";

/// The variable naming a Swift edition's command to run.
pub const ENGINE: &str = "MUTASTIC_SWIFT_ENGINE";

/// Whether there's a Swift edition to run: one `MUTASTIC_SWIFT_ENGINE` names, or one installed.
pub fn present() -> bool {
    std::env::var_os(ENGINE).is_some_and(|given| !given.is_empty()) || installed().is_some()
}

/// The Swift edition's command: the one `MUTASTIC_SWIFT_ENGINE` names, or else one installed.
/// Without either, the refusal that says the Swift edition isn't released yet, for the project
/// `route` found.
pub fn engine(route: &Route) -> Result<PathBuf, Failure> {
    let Some(given) = std::env::var_os(ENGINE).filter(|given| !given.is_empty()) else {
        return installed().ok_or_else(|| Code::SwiftEdition.with(unreleased(route)));
    };
    let given = PathBuf::from(given);
    if given.is_file() {
        Ok(given)
    } else {
        Err(Code::SwiftEdition.with(format!(
            "{ENGINE} is {}, which isn't a file: it names a Swift edition's mutastic, such as one \
             built from its source",
            given.display()
        )))
    }
}

/// The installed Swift edition's command, if there's one where releases are kept.
pub fn installed() -> Option<PathBuf> {
    installed_version().map(|(_, command)| command)
}

/// The installed Swift edition that runs, if there's one where releases are kept: its version and
/// its command.
fn installed_version() -> Option<(String, PathBuf)> {
    let home = crate::java::home().ok()?;
    let version = chosen(env!("CARGO_PKG_VERSION"), &kept(&home))?;
    let command = command(&home, &version);
    Some((version, command))
}

/// The Swift edition that runs, found without running it on a project: its version and its
/// command: the one `MUTASTIC_SWIFT_ENGINE` names, by the version it says it is, or else the one
/// installed.
pub fn version() -> Option<(String, PathBuf)> {
    let Some(given) = std::env::var_os(ENGINE).filter(|given| !given.is_empty()) else {
        return installed_version();
    };
    let given = PathBuf::from(given);
    let output = Command::new(&given).arg("--version").output().ok()?;
    let printed = String::from_utf8_lossy(&output.stdout);
    // `mutastic-swift 1.5.0`: the version is its last word.
    let version = printed
        .lines()
        .next()?
        .split_whitespace()
        .last()?
        .to_string();
    Some((version, given))
}

/// The command of the Swift edition `version` installed in `home`.
fn command(home: &Path, version: &str) -> PathBuf {
    home.join(format!("swift-{version}")).join(COMMAND)
}

const COMMAND: &str = if cfg!(windows) {
    "mutastic-swift.exe"
} else {
    "mutastic-swift"
};

/// The versions of the Swift edition installed in `home`.
fn kept(home: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(home) else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let version = name.strip_prefix("swift-")?.to_string();
            crate::java::release_numbers(&version)?;
            command(home, &version).is_file().then_some(version)
        })
        .collect()
}

/// Which of the `kept` versions runs for this mutastic, `own`: the newest of its major and minor
/// version, or else the newest.
fn chosen(own: &str, kept: &[String]) -> Option<String> {
    crate::java::newest_patch(own, kept).or_else(|| {
        kept.iter()
            .filter_map(|version| Some((crate::java::release_numbers(version)?, version)))
            .max()
            .map(|(_, version)| version.clone())
    })
}

/// What a Swift project is told: what it is, that the Swift edition isn't out, and how to run one
/// built from its source meanwhile.
fn unreleased(route: &Route) -> String {
    let what = match (&route.project, route.build) {
        (Some(project), Some(build)) => {
            let name = project.file_name().map_or_else(
                || project.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            format!("{name} is {}, and the", kind(build))
        }
        _ => "the".to_string(),
    };
    format!(
        "{what} Swift edition isn't released yet: it's planned for {PLANNED}. Until then mutastic \
         tests Rust, Maven and Gradle projects. To run a Swift edition built from its source, name \
         its mutastic in {ENGINE}:\n  {ENGINE}=<path to its mutastic> mutastic run"
    )
}

/// What a Swift build file makes its directory, as a person says it.
fn kind(build: &str) -> &'static str {
    match build {
        ".xcworkspace" => "an Xcode workspace",
        ".xcodeproj" => "an Xcode project",
        _ => "a Swift package",
    }
}

/// Runs the Swift edition at `command` with `args`, as they were given: its output and exit status
/// are the command's. On Unix it takes this process's place, so signals reach it as they would
/// directly.
pub fn forward(command: &Path, args: &[String]) -> ExitCode {
    let mut process = Command::new(command);
    process.args(args);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let error = process.exec();
        stderr_line!(
            "mutastic: couldn't run the Swift edition at {}: {error}",
            command.display()
        );
        ExitCode::from(2)
    }
    #[cfg(not(unix))]
    match process.status() {
        Ok(status) => ExitCode::from(status.code().unwrap_or(2).clamp(0, 255) as u8),
        Err(error) => {
            stderr_line!(
                "mutastic: couldn't run the Swift edition at {}: {error}",
                command.display()
            );
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edition::Edition;

    fn route(project: Option<&str>, build: Option<&'static str>) -> Route {
        Route {
            edition: Edition::Swift,
            project: project.map(PathBuf::from),
            build,
        }
    }

    #[test]
    fn a_swift_project_is_told_the_edition_isnt_out_and_what_to_do() {
        let said = unreleased(&route(Some("/home/you/shop"), Some("Package.swift")));
        assert!(
            said.starts_with(
                "shop is a Swift package, and the Swift edition isn't released yet: it's planned \
                 for 1.5."
            ),
            "{said}"
        );
        assert!(said.ends_with("\n  MUTASTIC_SWIFT_ENGINE=<path to its mutastic> mutastic run"));
        let xcode = unreleased(&route(Some("/home/you/App"), Some(".xcodeproj")));
        assert!(
            xcode.starts_with("App is an Xcode project, and the"),
            "{xcode}"
        );
        let workspace = unreleased(&route(Some("/w/App"), Some(".xcworkspace")));
        assert!(workspace.starts_with("App is an Xcode workspace, and the"));
        assert!(unreleased(&route(None, None)).starts_with("the Swift edition isn't released yet"));
    }

    #[test]
    fn the_newest_of_this_minor_version_runs_or_else_the_newest() {
        let kept = |versions: &[&str]| versions.iter().map(ToString::to_string).collect::<Vec<_>>();
        let three = kept(&["1.4.0", "1.5.2", "1.5.10", "1.6.0"]);
        assert_eq!(chosen("1.5.0", &three).as_deref(), Some("1.5.10"));
        assert_eq!(chosen("1.4.3", &three).as_deref(), Some("1.4.0"));
        assert_eq!(chosen("1.3.0", &three).as_deref(), Some("1.6.0"));
        assert_eq!(chosen("1.5.0", &[]), None);
    }

    #[test]
    fn an_installed_edition_is_one_with_its_command() {
        let home = std::env::temp_dir().join(format!("mutastic-swift-kept-{}", std::process::id()));
        std::fs::create_dir_all(home.join("swift-1.5.0")).unwrap();
        std::fs::write(home.join("swift-1.5.0").join(COMMAND), "").unwrap();
        std::fs::create_dir_all(home.join("swift-1.6.0")).unwrap();
        std::fs::create_dir_all(home.join("swift-next")).unwrap();
        std::fs::write(home.join("swift-next").join(COMMAND), "").unwrap();
        let found = kept(&home);
        std::fs::remove_dir_all(&home).unwrap();
        assert_eq!(found, ["1.5.0"]);
    }
}
