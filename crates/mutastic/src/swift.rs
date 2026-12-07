//! The Swift edition, for a SwiftPM package or an Xcode project: the one `MUTASTIC_SWIFT_ENGINE`
//! names, or else one installed where releases are kept, `~/.mutastic/swift-<version>/` with its
//! command at `mutastic-swift` (as its `just install` and its release archives lay it out), which
//! is handed the command unchanged, as [`java`] hands the Java edition its.
//!
//! Of those installed, the newest of this mutastic's major and minor version runs, as the editions
//! release each minor together; with none of it, the newest installed.
//!
//! With neither, and a release published for this machine, it's fetched the first time, as the Java
//! edition is: `mutastic-swift-<version>-<os>-<arch>.tar.gz` from the Swift edition's releases,
//! checked against the release's `SHA256SUMS` when it has one, and kept, its top directory's
//! contents, `mutastic-swift` and `synsites` side by side, in `swift-<version>/`.
//!
//! [`java`]: crate::java

#![expect(clippy::disallowed_methods, reason = "starts the Swift edition")]

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

use crate::edition::Route;
use crate::failure::{Code, Failure};

/// The variable naming a Swift edition's command to run.
pub const ENGINE: &str = "MUTASTIC_SWIFT_ENGINE";

/// Where the Swift edition's releases are, unless `MUTASTIC_SWIFT_RELEASES` says.
pub const RELEASES: &str = "https://github.com/mutastic/mutastic-swift/releases";

/// The Swift edition, as releases are kept: `swift-<version>/` in mutastic's home.
const SHELF: crate::java::Shelf = crate::java::Shelf {
    edition: "Swift edition",
    seen: ".swift-releases",
    kept,
};

/// The machine a Swift edition is released for, by the name its archive has: `<os>-<arch>`. On
/// Linux its build is glibc's, whichever libc this mutastic was built for, as the site finder
/// carries the Swift runtime in it.
fn target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        _ => None,
    }
}

fn releases() -> String {
    std::env::var("MUTASTIC_SWIFT_RELEASES")
        .ok()
        .filter(|base| !base.is_empty())
        .unwrap_or_else(|| RELEASES.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// Whether there's a Swift edition to run: one `MUTASTIC_SWIFT_ENGINE` names, or one installed.
pub fn present() -> bool {
    std::env::var_os(ENGINE).is_some_and(|given| !given.is_empty()) || installed().is_some()
}

/// The Swift edition's command, once it's started: the one `MUTASTIC_SWIFT_ENGINE` names, or else
/// one installed. Without either, the one fetched, or the refusal that says none could be, for the
/// project `route` found. It's a native command, which a machine with an older C library than it
/// was built for can't start, so it's run once with `--version` every time; that costs little.
pub fn engine(route: &Route) -> Result<PathBuf, Failure> {
    let command = found(route)?;
    crate::java::starts(&command, &SHELF, None).map_err(|why| Code::SwiftEdition.with(why))?;
    Ok(command)
}

fn found(route: &Route) -> Result<PathBuf, Failure> {
    let Some(given) = std::env::var_os(ENGINE).filter(|given| !given.is_empty()) else {
        if let Some(installed) = installed() {
            return Ok(installed);
        }
        return fetched(route);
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

/// The Swift edition fetched now: the release for this mutastic, from 1.0.0 the newest of its
/// major and minor version, else the latest. With no release found to fetch, offline say, the
/// refusal that says so and what to do; with one that can't be fetched or kept, why.
fn fetched(route: &Route) -> Result<PathBuf, Failure> {
    let refused = |said: String| Code::SwiftEdition.with(said);
    let home = crate::java::home().map_err(refused)?;
    let releases = releases();
    let own = env!("CARGO_PKG_VERSION");
    let version = if crate::java::line(own).is_some() {
        crate::java::matched(&home, &SHELF, &releases, own, crate::java::now(), || {
            crate::java::published(&releases, &SHELF)
        })
    } else {
        crate::java::latest(&releases, &SHELF)
    };
    let Ok(version) = version else {
        return Err(refused(unfetched(route)));
    };
    // Asked once there's a release to fetch.
    let Some(target) = target() else {
        return Err(refused(elsewhere(
            std::env::consts::OS,
            std::env::consts::ARCH,
        )));
    };
    fetch(&home, (&version, target), &releases).map_err(refused)?;
    Ok(command(&home, &version))
}

/// What a Swift project on `os`, a machine no Swift edition is released for, is told: where the
/// Swift edition runs, and on Windows how to run it from there.
fn elsewhere(os: &str, arch: &str) -> String {
    let here = match os {
        "windows" => "Windows",
        other => other,
    };
    let said = format!(
        "the Swift edition tests Swift projects on macOS and Linux, and this is {here} ({arch})"
    );
    if os == "windows" {
        format!(
            "{said}.\nOn Windows, run it in WSL, which is Linux, with Swift and mutastic \
             installed there:\n  wsl mutastic run"
        )
    } else {
        format!("{said}: no Swift edition is released for it")
    }
}

/// Downloads, checks and unpacks the Swift edition `version` for `target` into `home`.
fn fetch(home: &Path, (version, target): (&str, &str), releases: &str) -> Result<(), String> {
    stderr_line!(
        "mutastic: this is a Swift project, so mutastic fetches its Swift edition, {version}, \
         into {}: once",
        home.display()
    );
    let work = home.join(format!(".fetching-swift-{}", std::process::id()));
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let kept = unpack(&work, home, (version, target), releases);
    std::fs::remove_dir_all(&work).ok();
    kept
}

fn unpack(
    work: &Path,
    home: &Path,
    (version, target): (&str, &str),
    releases: &str,
) -> Result<(), String> {
    let top = format!("mutastic-swift-{version}-{target}");
    let name = format!("{top}.tar.gz");
    let tar = work.join(&name);
    if !crate::java::download(
        &format!("{releases}/download/v{version}/{name}"),
        &tar,
        &SHELF,
    )? {
        return Err(format!(
            "no Swift edition {version} is published for {target} at {releases}"
        ));
    }
    crate::java::verify(&tar, (&name, version), releases, &SHELF)?;
    // Unpacked from inside `work`, by the archive's bare name, as the Java edition's is.
    let unpacked = Command::new("tar")
        .arg("-xzf")
        .arg(&name)
        .current_dir(work)
        .status()
        .map_err(|_| "fetching the Swift edition needs tar, which isn't on the PATH".to_string())?;
    let release = work.join(&top);
    if !unpacked.success() || !release.join(COMMAND).is_file() {
        return Err(format!(
            "the Swift edition's download, {name}, had no mutastic-swift command in it"
        ));
    }
    let destination = home.join(format!("swift-{version}"));
    // Another run may have kept it meanwhile: theirs is as good.
    if std::fs::rename(&release, &destination).is_err() && !command(home, version).is_file() {
        return Err(format!(
            "couldn't keep the Swift edition in {}",
            destination.display()
        ));
    }
    Ok(())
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

/// What a Swift project is told when no Swift edition is installed and no release of it could be
/// found to fetch: what it is, what to check, and how to run one built from its source.
fn unfetched(route: &Route) -> String {
    let what = match (&route.project, route.build) {
        (Some(project), Some(build)) => {
            let name = project.file_name().map_or_else(
                || project.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            );
            format!("{name} is {}, but no", kind(build))
        }
        _ => "no".to_string(),
    };
    format!(
        "{what} Swift edition is installed, and mutastic couldn't find a release of it to fetch: \
         check the connection, or set MUTASTIC_SWIFT_RELEASES to a mirror. To run a Swift edition \
         built from its source, name its mutastic in {ENGINE}:\n  {ENGINE}=<path to its mutastic> \
         mutastic run"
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
    fn a_swift_project_is_told_no_edition_could_be_fetched_and_what_to_do() {
        let said = unfetched(&route(Some("/home/you/shop"), Some("Package.swift")));
        assert!(
            said.starts_with(
                "shop is a Swift package, but no Swift edition is installed, and mutastic \
                 couldn't find a release of it to fetch: check the connection"
            ),
            "{said}"
        );
        assert!(said.ends_with("\n  MUTASTIC_SWIFT_ENGINE=<path to its mutastic> mutastic run"));
        let xcode = unfetched(&route(Some("/home/you/App"), Some(".xcodeproj")));
        assert!(
            xcode.starts_with("App is an Xcode project, but no"),
            "{xcode}"
        );
        let workspace = unfetched(&route(Some("/w/App"), Some(".xcworkspace")));
        assert!(workspace.starts_with("App is an Xcode workspace, but no"));
        assert!(unfetched(&route(None, None)).starts_with("no Swift edition is installed"));
    }

    #[test]
    fn windows_is_told_where_the_swift_edition_runs_and_how_to_run_it_there() {
        assert_eq!(
            elsewhere("windows", "x86_64"),
            "the Swift edition tests Swift projects on macOS and Linux, and this is Windows \
             (x86_64).\nOn Windows, run it in WSL, which is Linux, with Swift and mutastic \
             installed there:\n  wsl mutastic run"
        );
        assert!(elsewhere("freebsd", "x86_64").ends_with(": no Swift edition is released for it"));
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
