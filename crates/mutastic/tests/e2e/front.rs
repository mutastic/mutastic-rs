//! `mutastic` is one command for both editions: in a Cargo project it runs itself, and in a Maven or
//! Gradle project it hands the command, unchanged, to the Java edition, which it fetches the first
//! time one is needed. These run the built binary with a stand-in Java edition, a shell script that
//! writes down what it was given, and a release directory on disk: never the network.

// Only where the file compiles: on Windows `cfg(unix)` below leaves nothing to start a process.
#![cfg_attr(
    unix,
    expect(clippy::disallowed_methods, reason = "runs mutastic as a user does")
)]
#![allow(
    clippy::unwrap_used,
    reason = "a helper here asserts as the tests it serves do: a value that isn't there fails the test"
)]
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha2::Digest;

/// A new, empty directory of the test's own.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join(format!("mutastic-front-{}", std::process::id()))
        .join(name);
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::canonicalize(dir).unwrap()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn executable(path: &Path, text: &str) {
    write(path, text);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// A stand-in for the Java edition: it writes its arguments, one a line, where `RECORD` says, and
/// the JDK it was given and the build's `JAVA_HOME` beside them, and exits with `FAKE_EXIT`.
const ENGINE: &str = "#!/bin/sh\n\
    if [ \"$1\" = --version ]; then echo 'mutastic 9.9.9'; exit 0; fi\n\
    printf '%s\\n' \"$@\" > \"$RECORD\"\n\
    printf '%s' \"$MUTASTIC_STDERR_TTY\" > \"$RECORD.tty\"\n\
    printf '%s\\n%s\\n' \"$MUTASTIC_JAVA_HOME\" \"$JAVA_HOME\" > \"$RECORD.jdk\"\n\
    exit \"${FAKE_EXIT:-0}\"\n";

/// The binary, with none of the settings a person's environment might hold.
fn mutastic(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_mutastic"));
    command
        .args(args)
        .current_dir(dir)
        .env_remove("MUTASTIC_JAVA_ENGINE")
        .env_remove("MUTASTIC_VERSION")
        .env_remove("MUTASTIC_JAVA_RELEASES")
        .env_remove("MUTASTIC_JAVA_HOME")
        // A Cargo project's build goes in its own `target`, as `common::mutastic_command` says.
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_BUILD_TARGET_DIR")
        // No Swift edition is published here: a Swift project is refused, not fetched from GitHub.
        .env(
            "MUTASTIC_SWIFT_RELEASES",
            format!("file://{}", dir.join("no-releases").display()),
        )
        .env("MUTASTIC_HOME", dir.join("home"))
        .env("NO_COLOR", "1");
    // As a person runs it, not an agent: a harness's variable picks the agent format.
    for harness in mutastic_core::harness::HARNESSES {
        command.env_remove(harness);
    }
    command
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Runs `command` to its end, or fails saying what couldn't start, and the system's reason: under
/// load, a fork can be refused.
fn output_of(command: &mut Command) -> Output {
    command.output().unwrap_or_else(|error| {
        panic!(
            "couldn't run {}: {error}",
            command.get_program().to_string_lossy()
        )
    })
}

/// How a run of the binary ended, a signal included, and all it printed, for a test that fails on
/// it: what failed once under a loaded machine says why when it fails again.
fn said(output: &Output) -> String {
    use std::os::unix::process::ExitStatusExt as _;
    let ended = match (output.status.code(), output.status.signal()) {
        (Some(code), _) => format!("exit {code}"),
        (None, Some(signal)) => format!("killed by signal {signal}"),
        (None, None) => output.status.to_string(),
    };
    format!(
        "{ended}, from {}\nstderr: {}\nstdout: {}",
        env!("CARGO_BIN_EXE_mutastic"),
        text(&output.stderr),
        text(&output.stdout)
    )
}

/// What the stand-in was given, or `None` when it never ran.
fn recorded(record: &Path) -> Option<Vec<String>> {
    let text = std::fs::read_to_string(record).ok()?;
    Some(text.lines().map(str::to_string).collect())
}

/// Runs `args` in `dir` with the stand-in Java edition, exiting with `exit`.
fn forwarded(root: &Path, dir: &Path, args: &[&str], exit: u8) -> (Output, Option<Vec<String>>) {
    let engine = root.join("engine/bin/mutastic");
    executable(&engine, ENGINE);
    let record = root.join("record");
    std::fs::remove_file(&record).ok();
    let output = busy_again(|| {
        output_of(
            mutastic(dir, args)
                .env("MUTASTIC_JAVA_ENGINE", &engine)
                .env("RECORD", &record)
                .env("FAKE_EXIT", exit.to_string()),
        )
    });
    (output, recorded(&record))
}

/// `run`, again while running the stand-in failed only because it was busy. Writing an executable
/// while another test's thread forks lets that child inherit the open file until it execs, and
/// running the file then fails with ETXTBSY; a moment later it's free. It says nothing of mutastic.
fn busy_again(mut run: impl FnMut() -> Output) -> Output {
    let mut output = run();
    for _ in 0..5 {
        if !text(&output.stderr).contains("Text file busy") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        output = run();
    }
    output
}

#[test]
fn a_java_project_gets_the_java_edition_with_every_argument_and_exit_status() {
    let root = scratch("forward");
    let maven = root.join("shop");
    write(&maven.join("pom.xml"), "<project/>");
    let gradle = root.join("game");
    write(&gradle.join("settings.gradle.kts"), "");
    let maven_path = maven.display().to_string();
    let cases: &[(&Path, &[&str], u8)] = &[
        (&root, &["gate", "check", &maven_path, "--hook=claude"], 0),
        (
            &root,
            &["run", &maven_path, ":app", "--since=main", "--threshold=70"],
            1,
        ),
        (&root, &["verify", "m855c8e3c,m1234abcd", &maven_path], 3),
        (&root, &["explain", "m855c8e3c", &maven_path], 4),
        (
            &root,
            &["ignore", "m855c8e3c", &maven_path, "--reason=a log line"],
            2,
        ),
        // A command only the Java edition has goes through too, from the project's own directory.
        (&gradle, &["next", "--top=3"], 0),
        (&gradle, &["run", "--help"], 0),
    ];
    for (dir, args, exit) in cases {
        let (output, given) = forwarded(&root, dir, args, *exit);
        let case = format!("{args:?} in {}, the stand-in exiting {exit}", dir.display());
        assert_eq!(
            output.status.code(),
            Some(i32::from(*exit)),
            "{case}: {}",
            said(&output)
        );
        assert_eq!(
            given.as_deref(),
            Some(
                args.iter()
                    .map(|a| a.to_string())
                    .collect::<Vec<_>>()
                    .as_slice()
            ),
            "{case}, what the stand-in at {} was given: {}",
            root.join("engine/bin/mutastic").display(),
            said(&output)
        );
    }
    // --edition is the front door's: the Java edition never sees it.
    let (output, given) = forwarded(&root, &maven, &["run", "--edition=java"], 0);
    assert_eq!(output.status.code(), Some(0), "{}", said(&output));
    assert_eq!(given.unwrap(), ["run"]);
}

/// The JDK can't tell whether stderr is a terminal, so the launcher says: here a pipe, and what a
/// start script said already stands.
#[test]
fn the_java_edition_is_told_whether_stderr_is_a_terminal() {
    let root = scratch("stderr-tty");
    let maven = root.join("shop");
    write(&maven.join("pom.xml"), "<project/>");
    let told = |preset: Option<&str>| {
        let engine = root.join("engine/bin/mutastic");
        executable(&engine, ENGINE);
        let record = root.join("record");
        let mut command = mutastic(&maven, &["run"]);
        command
            .env("MUTASTIC_JAVA_ENGINE", &engine)
            .env("RECORD", &record)
            .env_remove("MUTASTIC_STDERR_TTY");
        if let Some(preset) = preset {
            command.env("MUTASTIC_STDERR_TTY", preset);
        }
        let output = busy_again(|| output_of(&mut command));
        assert_eq!(output.status.code(), Some(0), "{}", said(&output));
        std::fs::read_to_string(root.join("record.tty")).unwrap()
    };
    assert_eq!(told(None), "0");
    assert_eq!(told(Some("1")), "1");
}

#[test]
fn a_rust_project_or_none_never_reaches_the_java_edition() {
    let root = scratch("rust");
    let crate_dir = root.join("crate");
    write(&crate_dir.join("Cargo.toml"), "");
    let nothing = root.join("nothing");
    std::fs::create_dir_all(&nothing).unwrap();
    for dir in [&crate_dir, &nothing] {
        // The plugins' gate in a project mutastic can't read: it says nothing, and lets the agent go.
        let (output, given) = forwarded(&root, dir, &["gate", "open", ".", "--hook=claude"], 9);
        assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
        assert_eq!(given, None, "{}", dir.display());
        assert!(!root.join("crate/home").exists() && !root.join("nothing/home").exists());
    }
    // --edition=rust wins over the build file.
    let maven = root.join("shop");
    write(&maven.join("pom.xml"), "<project/>");
    let (output, given) = forwarded(
        &root,
        &maven,
        &["gate", "open", "--edition=rust", "--hook=claude"],
        9,
    );
    assert_eq!((output.status.code(), given), (Some(0), None));
}

#[test]
fn a_mixed_tree_runs_the_edition_of_the_directory_pointed_at() {
    let root = scratch("mixed");
    let game = root.join("tictactoe");
    write(&game.join("settings.gradle.kts"), "");
    write(&game.join("native/build.gradle.kts"), "");
    write(&game.join("native/src/main/rust/Cargo.toml"), "");
    let (output, given) = forwarded(&root, &game, &["run"], 0);
    assert_eq!(given.unwrap(), ["run"]);
    let note = text(&output.stderr);
    assert!(
        note.starts_with("mutastic: tictactoe is a Gradle build, so the Java edition runs here. It also holds a Rust crate")
            && note.ends_with("\n  mutastic run native/src/main/rust\n"),
        "{note}"
    );
    let (_, given) = forwarded(
        &root,
        &game.join("native/src/main/rust"),
        &["gate", "open", "--hook=claude"],
        9,
    );
    assert_eq!(given, None);
    // Both build files in one directory: the person says which.
    write(&game.join("Cargo.toml"), "");
    let (output, given) = forwarded(&root, &game, &["run"], 0);
    assert_eq!((output.status.code(), given), (Some(2), None));
    assert!(text(&output.stderr).contains("say which with --edition=rust or --edition=java"));
    let (output, given) = forwarded(&root, &game, &["run", "--edition=java"], 0);
    assert_eq!(
        (output.status.code(), given.unwrap()),
        (Some(0), vec!["run".to_string()])
    );
}

/// A release directory as GitHub serves one, `download/v<version>/…`, with the Java edition's
/// archive in it, and a JDK that says it's the one given.
struct Releases {
    root: PathBuf,
    url: String,
    jdk: PathBuf,
}

impl Releases {
    fn new(root: &Path, jdk: u32) -> Releases {
        let dir = root.join("releases");
        let java = root.join(format!("jdk{jdk}"));
        executable(
            &java.join("bin/java"),
            &format!("#!/bin/sh\necho '    java.specification.version = {jdk}' >&2\n"),
        );
        Releases {
            url: format!("file://{}", dir.display()),
            root: dir,
            jdk: java,
        }
    }

    /// Publishes `version`, its SHA256SUMS saying `sum` for it, or its own checksum.
    fn publish(&self, version: &str, sum: Option<&str>) {
        self.publish_engine(version, sum, ENGINE);
    }

    /// Publishes `version` with `engine` as its command.
    fn publish_engine(&self, version: &str, sum: Option<&str>, engine: &str) {
        let stage = self.root.join("stage");
        executable(
            &stage.join(format!("mutastic-{version}/bin/mutastic")),
            engine,
        );
        let at = self.root.join(format!("download/v{version}"));
        std::fs::create_dir_all(&at).unwrap();
        let tar = at.join(format!("mutastic-{version}.tar"));
        let packed = Command::new("tar")
            .arg("-cf")
            .arg(&tar)
            .arg("-C")
            .arg(&stage)
            .arg(format!("mutastic-{version}"))
            .status()
            .unwrap();
        assert!(packed.success());
        std::fs::remove_dir_all(&stage).unwrap();
        let digest = sha2::Sha256::digest(std::fs::read(&tar).unwrap());
        let actual: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        write(
            &at.join("SHA256SUMS"),
            &format!("{}  mutastic-{version}.tar\n", sum.unwrap_or(&actual)),
        );
    }

    fn run(&self, dir: &Path, args: &[&str], version: &str) -> (Output, Option<Vec<String>>) {
        let record = dir.join("record");
        std::fs::remove_file(&record).ok();
        let output = mutastic(dir, args)
            .env("MUTASTIC_VERSION", version)
            .env("MUTASTIC_JAVA_RELEASES", &self.url)
            .env("JAVA_HOME", &self.jdk)
            .env("RECORD", &record)
            .output()
            .unwrap();
        (output, recorded(&record))
    }
}

#[test]
fn the_java_edition_is_fetched_once_checked_and_kept() {
    let root = scratch("fetch");
    let shop = root.join("shop");
    write(&shop.join("pom.xml"), "<project/>");
    let home = shop.join("home");
    let releases = Releases::new(&root, 25);
    // A Java patch of this native's own major.minor: from 1.0.0 that's the only line it runs.
    let java = format!(
        "{}.{}.9",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    );
    releases.publish(&java, None);

    let version = mutastic(&shop, &["--version"]).output().unwrap();
    assert_eq!(
        text(&version.stdout).lines().nth(2),
        Some(
            "Java edition: not fetched yet, which happens the first time mutastic runs in a Maven or Gradle project"
        )
    );

    let (output, given) = releases.run(&shop, &["verify", "m855c8e3c"], &java);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(given.unwrap(), ["verify", "m855c8e3c"]);
    // The Java edition runs on a JDK 25 or later found for it, the newest, which may be this
    // machine's own; the build keeps the JAVA_HOME it was given.
    let jdk = std::fs::read_to_string(shop.join("record.jdk")).unwrap();
    let (engine_jdk, build_jdk) = jdk.split_once('\n').unwrap();
    assert!(!engine_jdk.is_empty(), "{jdk}");
    assert_eq!(build_jdk.trim_end(), releases.jdk.display().to_string());
    assert!(text(&output.stderr).contains(&format!("fetches its Java edition, {java}")));
    assert!(home.join(format!("mutastic-{java}/bin/mutastic")).is_file());
    let left: Vec<_> = std::fs::read_dir(&home)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, [std::ffi::OsString::from(format!("mutastic-{java}"))]);

    // Kept: the next run fetches nothing, even with the release gone, and finds it unasked.
    std::fs::remove_dir_all(releases.root.join(format!("download/v{java}"))).unwrap();
    let (output, given) = releases.run(&shop, &["run"], "");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(given.unwrap(), ["run"]);
    assert_eq!(text(&output.stderr), "");
    let version = mutastic(&shop, &["--version"]).output().unwrap();
    assert_eq!(
        text(&version.stdout).lines().nth(2).unwrap(),
        format!(
            "Java edition {java}, at {}",
            home.join(format!("mutastic-{java}/bin/mutastic")).display()
        )
    );
}

#[test]
fn an_edition_whose_server_is_down_for_a_moment_is_fetched() {
    let root = scratch("fetch-down");
    let shop = root.join("shop");
    write(&shop.join("pom.xml"), "<project/>");
    let mut releases = Releases::new(&root, 25);
    releases.publish("9.9.9", None);
    releases.url = format!("{}/releases", down_at_first(root.clone()));
    let (output, given) = releases.run(&shop, &["run"], "9.9.9");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(given.unwrap(), ["run"]);
}

#[test]
fn a_download_that_fails_its_checksum_or_a_jdk_too_old_keeps_nothing() {
    let root = scratch("refused");
    let shop = root.join("shop");
    write(&shop.join("pom.xml"), "<project/>");
    let home = shop.join("home");
    let releases = Releases::new(&root, 25);
    releases.publish("9.9.8", Some(&"0".repeat(64)));
    let (output, given) = releases.run(&shop, &["run"], "9.9.8");
    assert_eq!((output.status.code(), given), (Some(2), None));
    assert_eq!(
        text(&output.stderr).lines().last(),
        Some(
            "mutastic: the Java edition's download doesn't match its checksum, so it wasn't kept: \
             mutastic-9.9.8.tar"
        ),
        "{}",
        text(&output.stderr)
    );
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0);

    // The JDK is checked before anything is downloaded: there's no 9.9.7 to download.
    let old = Releases::new(&root.join("old"), 17);
    let record = shop.join("record");
    let output = mutastic(&shop, &["run"])
        .env("MUTASTIC_VERSION", "9.9.7")
        .env("MUTASTIC_JAVA_RELEASES", &old.url)
        .env("MUTASTIC_JAVA_HOME", &old.jdk)
        .env("RECORD", &record)
        .output()
        .unwrap();
    assert_eq!((output.status.code(), recorded(&record)), (Some(2), None));
    assert!(
        text(&output.stderr).contains(&format!(
            "MUTASTIC_JAVA_HOME is {}, which isn't a JDK 25 or later: point it at one, or unset it",
            old.jdk.display()
        )),
        "{}",
        text(&output.stderr)
    );
}

/// `MUTASTIC_JAVA_HOME` is taken as it is, and the build keeps its own `JAVA_HOME`.
#[test]
fn mutastic_java_home_runs_the_java_edition_and_the_build_keeps_its_own() {
    let root = scratch("named-jdk");
    let shop = root.join("shop");
    write(&shop.join("pom.xml"), "<project/>");
    let releases = Releases::new(&root, 25);
    let named = Releases::new(&root.join("named"), 26).jdk;
    // Read from its release file, as a real JDK's is: no script to run while another test forks.
    write(&named.join("release"), "JAVA_VERSION=\"26.0.1\"\n");
    let java = format!(
        "{}.{}.9",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    );
    releases.publish(&java, None);
    let record = shop.join("record");
    let output = mutastic(&shop, &["run"])
        .env("MUTASTIC_VERSION", &java)
        .env("MUTASTIC_JAVA_RELEASES", &releases.url)
        .env("MUTASTIC_JAVA_HOME", &named)
        .env("JAVA_HOME", root.join("jdk17"))
        .env("RECORD", &record)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(
        std::fs::read_to_string(shop.join("record.jdk")).unwrap(),
        format!("{}\n{}\n", named.display(), root.join("jdk17").display())
    );
}

/// The installer, `scripts/install.sh`, on releases on disk as the release workflow lays them out:
/// one archive a system, by its os and architecture, and SHA256SUMS; before 1.5.0, by Rust's
/// target.
fn install(root: &Path, sum: Option<&str>) -> (Output, PathBuf) {
    install_version(root, sum, "9.9.9")
}

fn install_version(root: &Path, sum: Option<&str>, version: &str) -> (Output, PathBuf) {
    let bin = root.join("bin");
    let output = installer(root, sum, version)
        .env("HOME", root)
        .env("MUTASTIC_HOME", root.join("home"))
        .env("MUTASTIC_BIN_DIR", &bin)
        .output()
        .unwrap();
    (output, bin)
}

/// The installer, to run on `version`, published under `root` with each archive's checksum, or
/// `sum`, as SHA256SUMS lists it. It gets only a `PATH` from this environment, as in a container,
/// so nothing here, such as a `MUTASTIC_HOME`, sends it elsewhere.
fn installer(root: &Path, sum: Option<&str>, version: &str) -> Command {
    let releases = root.join("releases");
    let at = releases.join(format!("download/v{version}"));
    std::fs::create_dir_all(&at).unwrap();
    let mut sums = String::new();
    let before = version.starts_with("0.") || version.starts_with("1.4.");
    for (system, target) in [
        ("macos-arm64", "aarch64-apple-darwin"),
        ("macos-x86_64", "x86_64-apple-darwin"),
        ("linux-x86_64", "x86_64-unknown-linux-musl"),
        ("linux-arm64", "aarch64-unknown-linux-musl"),
    ] {
        let name = format!(
            "mutastic-{version}-{}",
            if before { target } else { system }
        );
        let stage = root.join("stage");
        executable(
            &stage.join(&name).join("mutastic"),
            &format!("#!/bin/sh\necho native {version}\n"),
        );
        executable(&stage.join(&name).join("cargo-mutastic"), "#!/bin/sh\n");
        let archive = at.join(format!("{name}.tar.gz"));
        let packed = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(&stage)
            .arg(&name)
            .status()
            .unwrap();
        assert!(packed.success());
        std::fs::remove_dir_all(&stage).unwrap();
        let digest = sha2::Sha256::digest(std::fs::read(&archive).unwrap());
        let actual: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
        sums.push_str(&format!("{}  {name}.tar.gz\n", sum.unwrap_or(&actual)));
    }
    write(&at.join("SHA256SUMS"), &sums);
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/install.sh");
    let mut command = Command::new("sh");
    command
        .arg(script)
        .env_clear()
        .env("PATH", std::env::var_os("PATH").unwrap())
        .env("MUTASTIC_NATIVE_VERSION", version)
        .env(
            "MUTASTIC_NATIVE_RELEASES",
            format!("file://{}", releases.display()),
        );
    command
}

#[test]
fn the_installer_checks_the_native_command_and_links_it() {
    let root = scratch("install");
    let (output, bin) = install(&root, None);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(text(&output.stdout).contains("mutastic: installed 9.9.9:"));
    // Off Windows, its last word names every project the native command runs, Swift's too.
    assert!(
        text(&output.stdout).contains(
            "in a SwiftPM package or Xcode project, it fetches its Swift edition the first time"
        ),
        "{}",
        text(&output.stdout)
    );
    assert!(
        text(&output.stdout)
            .contains("a Cargo, Maven, Gradle, SwiftPM or Xcode project: mutastic run"),
        "{}",
        text(&output.stdout)
    );
    let ran = Command::new(bin.join("mutastic")).output().unwrap();
    assert_eq!(text(&ran.stdout), "native 9.9.9\n");
    assert!(bin.join("cargo-mutastic").is_file());

    let root = scratch("install-refused");
    let (output, bin) = install(&root, Some(&"0".repeat(64)));
    assert_eq!(output.status.code(), Some(1));
    assert!(text(&output.stderr).contains("doesn't match its checksum: not installed"));
    assert!(!bin.join("mutastic").exists());

    // A release from before 1.5.0 named its archives by Rust's target, which the installer asks
    // for there.
    let root = scratch("install-before");
    let (output, bin) = install_version(&root, None, "1.4.0");
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let ran = Command::new(bin.join("mutastic")).output().unwrap();
    assert_eq!(text(&ran.stdout), "native 1.4.0\n");
}

/// A server for `root`'s files that answers the first request for each with a 504, as GitHub's
/// downloads are now and then. Its address, `http://127.0.0.1:<port>`.
fn down_at_first(root: PathBuf) -> String {
    use std::io::{BufRead as _, Write as _};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let mut asked = std::collections::BTreeSet::new();
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut reader = std::io::BufReader::new(&stream);
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            while reader.read_line(&mut String::new()).unwrap() > 2 {}
            let path = request.split(' ').nth(1).unwrap().to_owned();
            let file = std::fs::read(root.join(path.trim_start_matches('/')));
            let (status, body) = match file {
                Err(_) => ("404 Not Found", Vec::new()),
                Ok(_) if asked.insert(path) => ("504 Gateway Timeout", Vec::new()),
                Ok(body) => ("200 OK", body),
            };
            let head = format!(
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    address
}

#[test]
fn the_installer_asks_a_server_that_is_down_for_a_moment_again() {
    let root = scratch("install-down");
    let mut command = installer(&root, None, "9.9.9");
    let releases = format!("{}/releases", down_at_first(root.clone()));
    let output = command
        .env("MUTASTIC_NATIVE_RELEASES", releases)
        .env("HOME", &root)
        .env("MUTASTIC_HOME", root.join("home"))
        .env("MUTASTIC_BIN_DIR", root.join("bin"))
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert!(root.join("bin/mutastic").is_file());
}

/// A container sets no `SHELL`, and `env -i` no `HOME` either: the installer installs with only a
/// `PATH` and where to install, says which line puts the commands on it, and with no `HOME` to
/// put them in, asks for one.
#[test]
fn the_installer_runs_in_a_bare_container() {
    let root = scratch("install-bare");
    let bin = root.join("bin");
    let output = installer(&root, None, "9.9.9")
        .env("MUTASTIC_HOME", root.join("home"))
        .env("MUTASTIC_BIN_DIR", &bin)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    assert_eq!(text(&output.stderr), "");
    // The line for any shell where sh is dash; macOS's sh is bash, which sets SHELL itself from
    // the person's account, so there it's that shell's.
    assert!(
        text(&output.stdout).contains(&format!("export PATH=\"{}:$PATH\"", bin.display())),
        "{}",
        text(&output.stdout)
    );
    let ran = Command::new(bin.join("mutastic")).output().unwrap();
    assert_eq!(text(&ran.stdout), "native 9.9.9\n");

    let root = scratch("install-homeless");
    let output = installer(&root, None, "9.9.9").output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        text(&output.stderr),
        "mutastic: HOME isn't set: set it, or MUTASTIC_HOME and MUTASTIC_BIN_DIR, to say where \
         mutastic goes\n"
    );
}

/// A Swift package or an Xcode project is the Swift edition's: with none named, installed or found
/// to fetch, refused with what to do; `MUTASTIC_SWIFT_ENGINE` naming one, or one installed, gets the
/// command as the Java edition does.
#[test]
fn a_swift_project_is_refused_until_a_swift_edition_is_named_or_installed() {
    let root = scratch("swift");
    let package = root.join("shop");
    write(
        &package.join("Package.swift"),
        "// swift-tools-version:6.0\n",
    );
    let app = root.join("App");
    std::fs::create_dir_all(app.join("App.xcodeproj")).unwrap();
    let workspace = root.join("Suite");
    std::fs::create_dir_all(workspace.join("Suite.xcworkspace")).unwrap();
    std::fs::create_dir_all(workspace.join("Suite.xcodeproj/project.xcworkspace")).unwrap();
    for (dir, said_first) in [
        (
            &package,
            "mutastic: shop is a Swift package, but no Swift edition is installed",
        ),
        (
            &app,
            "mutastic: App is an Xcode project, but no Swift edition is installed",
        ),
        (
            &workspace,
            "mutastic: Suite is an Xcode workspace, but no Swift edition is installed",
        ),
    ] {
        let output = output_of(mutastic(dir, &["run"]).env_remove("MUTASTIC_SWIFT_ENGINE"));
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        let stderr = text(&output.stderr);
        assert!(stderr.starts_with(said_first), "{stderr}");
        assert!(
            stderr.contains("\n  MUTASTIC_SWIFT_ENGINE=<path to its mutastic> mutastic run"),
            "{stderr}"
        );
        let event = output_of(
            mutastic(dir, &["run", "--format=jsonl"]).env_remove("MUTASTIC_SWIFT_ENGINE"),
        );
        assert!(
            text(&event.stdout).contains("\"code\":\"swift-edition\""),
            "{}",
            said(&event)
        );
    }
    // A source directory below the package is the package's.
    std::fs::create_dir_all(package.join("Sources/Shop")).unwrap();
    let below = output_of(
        mutastic(&package.join("Sources/Shop"), &["mutants"]).env_remove("MUTASTIC_SWIFT_ENGINE"),
    );
    assert!(text(&below.stderr).starts_with("mutastic: shop is a Swift package"));

    // The plugins' gate, with no Swift edition: as in any project mutastic can't read, it lets
    // the agent go.
    let gate = output_of(
        mutastic(&package, &["gate", "open", ".", "--hook=claude"])
            .env_remove("MUTASTIC_SWIFT_ENGINE"),
    );
    assert_eq!(gate.status.code(), Some(0), "{}", said(&gate));

    // A Swift edition built from its source gets every argument, but --edition, and its exit
    // status is the command's.
    let engine = root.join("swift-engine/mutastic");
    executable(&engine, ENGINE);
    let record = root.join("record");
    for (args, given) in [
        (&["run", "--since=main"][..], &["run", "--since=main"][..]),
        (
            &["gate", "check", "--hook=claude"][..],
            &["gate", "check", "--hook=claude"][..],
        ),
        (&["run", "--edition=swift"][..], &["run"][..]),
    ] {
        std::fs::remove_file(&record).ok();
        let output = busy_again(|| {
            output_of(
                mutastic(&package, args)
                    .env("MUTASTIC_SWIFT_ENGINE", &engine)
                    .env("RECORD", &record)
                    .env("FAKE_EXIT", "3"),
            )
        });
        assert_eq!(output.status.code(), Some(3), "{args:?}: {}", said(&output));
        assert_eq!(recorded(&record).unwrap(), given, "{args:?}");
    }
    let swift_line = |engine: Option<&Path>| {
        let mut command = mutastic(&package, &["--version"]);
        match engine {
            Some(engine) => command.env("MUTASTIC_SWIFT_ENGINE", engine),
            None => command.env_remove("MUTASTIC_SWIFT_ENGINE"),
        };
        text(&output_of(&mut command).stdout)
            .lines()
            .nth(3)
            .map(str::to_string)
    };
    // --version names the one built from its source by the version it says.
    assert_eq!(
        swift_line(Some(&engine)),
        Some(format!("Swift edition 9.9.9, at {}", engine.display()))
    );
    assert_eq!(
        swift_line(None).as_deref(),
        Some("Swift edition: not installed")
    );
    let missing =
        output_of(mutastic(&package, &["run"]).env("MUTASTIC_SWIFT_ENGINE", root.join("nowhere")));
    assert_eq!(missing.status.code(), Some(2));
    assert!(
        text(&missing.stderr).contains("which isn't a file: it names a Swift edition's mutastic"),
        "{}",
        said(&missing)
    );

    // One installed where releases are kept, as the Swift edition's `just install` lays it out,
    // runs with no setting and no --edition, and --version names it.
    let installed = package.join("home/swift-1.5.0/mutastic-swift");
    executable(&installed, ENGINE);
    assert_eq!(
        swift_line(None),
        Some(format!("Swift edition 1.5.0, at {}", installed.display()))
    );
    std::fs::remove_file(&record).ok();
    let output = busy_again(|| {
        output_of(
            mutastic(&package, &["run", "--since=main"])
                .env_remove("MUTASTIC_SWIFT_ENGINE")
                .env("RECORD", &record)
                .env("FAKE_EXIT", "3"),
        )
    });
    assert_eq!(output.status.code(), Some(3), "{}", said(&output));
    assert_eq!(recorded(&record).unwrap(), ["run", "--since=main"]);

    // So is the plugins' gate, which the installed Swift edition now runs, its exit status the
    // hook's.
    std::fs::remove_file(&record).ok();
    let gate = busy_again(|| {
        output_of(
            mutastic(&package, &["gate", "open", ".", "--hook=claude"])
                .env_remove("MUTASTIC_SWIFT_ENGINE")
                .env("RECORD", &record)
                .env("FAKE_EXIT", "3"),
        )
    });
    assert_eq!(gate.status.code(), Some(3), "{}", said(&gate));
    assert_eq!(
        recorded(&record).unwrap(),
        ["gate", "open", ".", "--hook=claude"]
    );
}

/// The Swift edition's release for this machine, `mutastic-swift-<version>-<target>.tar.gz`, as
/// GitHub serves it under `download/v<version>/`, with a feed naming it and its checksum.
fn publish_swift(root: &Path, version: &str, target: &str) -> String {
    let releases = root.join("swift-releases");
    let top = format!("mutastic-swift-{version}-{target}");
    let stage = root.join("swift-stage");
    executable(&stage.join(&top).join("mutastic-swift"), ENGINE);
    write(&stage.join(&top).join("synsites"), "");
    let at = releases.join(format!("download/v{version}"));
    std::fs::create_dir_all(&at).unwrap();
    let name = format!("{top}.tar.gz");
    let packed = Command::new("tar")
        .arg("-czf")
        .arg(at.join(&name))
        .arg("-C")
        .arg(&stage)
        .arg(&top)
        .status()
        .unwrap();
    assert!(packed.success());
    std::fs::remove_dir_all(&stage).unwrap();
    let digest = sha2::Sha256::digest(std::fs::read(at.join(&name)).unwrap());
    let sum: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    write(&at.join("SHA256SUMS"), &format!("{sum}  {name}\n"));
    write(
        &root.join("swift-releases.atom"),
        &format!(
            "<link href=\"https://github.com/mutastic/mutastic-swift/releases/tag/v{version}\"/>"
        ),
    );
    format!("file://{}", releases.display())
}

/// This machine's Swift release target, as the Swift edition's archives are named.
fn swift_target() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux-x86_64"),
        ("linux", "aarch64") => Some("linux-arm64"),
        ("macos", "aarch64") => Some("macos-arm64"),
        ("macos", "x86_64") => Some("macos-x86_64"),
        _ => None,
    }
}

/// In a Swift project with no Swift edition named or installed, a release published for this
/// machine is fetched the first time, checked against its SHA256SUMS, and kept in `swift-<version>/`
/// with the site finder beside it; the next run fetches nothing. A release with no archive for
/// this machine says so.
#[cfg(unix)]
#[test]
fn the_swift_edition_is_fetched_once_checked_and_kept() {
    let target = swift_target().expect("a Unix this test runs on has a Swift edition target");
    let root = scratch("swift-fetch");
    let package = root.join("shop");
    write(
        &package.join("Package.swift"),
        "// swift-tools-version:6.0\n",
    );
    let version = format!(
        "{}.{}.9",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    );
    let releases = publish_swift(&root, &version, target);
    let record = package.join("record");
    let run = || {
        output_of(
            mutastic(&package, &["run", "--threshold=70"])
                .env_remove("MUTASTIC_SWIFT_ENGINE")
                .env("MUTASTIC_SWIFT_RELEASES", &releases)
                .env("RECORD", &record),
        )
    };
    let first = run();
    assert_eq!(first.status.code(), Some(0), "{}", said(&first));
    assert_eq!(recorded(&record).unwrap(), ["run", "--threshold=70"]);
    assert!(
        text(&first.stderr).contains(&format!("fetches its Swift edition, {version}")),
        "{}",
        said(&first)
    );
    let kept = package.join(format!("home/swift-{version}"));
    assert!(kept.join("mutastic-swift").is_file());
    assert!(kept.join("synsites").is_file());

    std::fs::remove_dir_all(root.join(format!("swift-releases/download/v{version}"))).unwrap();
    std::fs::remove_file(&record).unwrap();
    let again = run();
    assert_eq!(again.status.code(), Some(0), "{}", said(&again));
    assert_eq!(text(&again.stderr), "");
    assert_eq!(recorded(&record).unwrap(), ["run", "--threshold=70"]);

    // A release with no archive for this machine says so.
    let other = root.join("other");
    write(&other.join("Package.swift"), "// swift-tools-version:6.0\n");
    let elsewhere = publish_swift(&root, &version, "linux-riscv64");
    let missing = output_of(
        mutastic(&other, &["run"])
            .env_remove("MUTASTIC_SWIFT_ENGINE")
            .env("MUTASTIC_SWIFT_RELEASES", &elsewhere),
    );
    assert_eq!(missing.status.code(), Some(2), "{}", said(&missing));
    assert!(
        text(&missing.stderr).contains(&format!(
            "no Swift edition {version} is published for {target}"
        )),
        "{}",
        said(&missing)
    );
}

/// An edition that can't start, as the loader says of one built for a newer C library than this
/// machine's: it exits 1 whatever it's asked.
const CANT_START: &str = "#!/bin/sh\n\
    echo \"$0: /lib/libc.so.6: version 'GLIBC_2.39' not found\" >&2\n\
    exit 1\n";

/// An edition that can't start ends the run with 2, saying why, not with 1, which a pipeline reads
/// as a score below the threshold; one that starts and scores below it still ends with 1.
#[cfg(unix)]
#[test]
fn a_swift_edition_that_cant_start_exits_2_and_says_why() {
    let root = scratch("swift-cant-start");
    let package = root.join("shop");
    write(
        &package.join("Package.swift"),
        "// swift-tools-version:6.0\n",
    );
    let broken = root.join("broken/mutastic-swift");
    executable(&broken, CANT_START);
    let output = busy_again(|| {
        output_of(
            mutastic(&package, &["run", "--threshold=70"]).env("MUTASTIC_SWIFT_ENGINE", &broken),
        )
    });
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert_eq!(
        text(&output.stderr),
        format!(
            "mutastic: the Swift edition at {0} couldn't start: {0}: /lib/libc.so.6: version \
             'GLIBC_2.39' not found\n",
            broken.display()
        )
    );

    // One that says nothing is told by how it ended.
    for (script, why) in [
        ("#!/bin/sh\nexit 1\n", "it exited 1, saying nothing"),
        ("#!/bin/sh\nkill -9 $$\n", "a signal ended it"),
    ] {
        let silent = root.join(format!("silent-{}/mutastic-swift", why.len()));
        executable(&silent, script);
        let output = busy_again(|| {
            output_of(mutastic(&package, &["run"]).env("MUTASTIC_SWIFT_ENGINE", &silent))
        });
        assert_eq!(output.status.code(), Some(2), "{}", said(&output));
        assert_eq!(
            text(&output.stderr),
            format!(
                "mutastic: the Swift edition at {} couldn't start: {why}\n",
                silent.display()
            )
        );
    }

    let engine = root.join("engine/mutastic-swift");
    executable(&engine, ENGINE);
    let record = package.join("record");
    let low = busy_again(|| {
        output_of(
            mutastic(&package, &["run", "--threshold=70"])
                .env("MUTASTIC_SWIFT_ENGINE", &engine)
                .env("RECORD", &record)
                .env("FAKE_EXIT", "1"),
        )
    });
    assert_eq!(low.status.code(), Some(1), "{}", said(&low));
    assert_eq!(recorded(&record).unwrap(), ["run", "--threshold=70"]);
}

/// A Java edition fetched is run once before it's trusted: one that can't start ends the run with 2,
/// saying why, and isn't kept, so the next run fetches it again rather than run it.
#[test]
fn a_java_edition_fetched_that_cant_start_exits_2_and_isnt_kept() {
    let root = scratch("java-cant-start");
    let shop = root.join("shop");
    write(&shop.join("pom.xml"), "<project/>");
    let releases = Releases::new(&root, 25);
    let version = format!(
        "{}.{}.9",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    );
    releases.publish_engine(&version, None, CANT_START);
    let (output, given) = releases.run(&shop, &["run"], &version);
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let launcher = shop.join(format!("home/mutastic-{version}/bin/mutastic"));
    assert!(
        text(&output.stderr).ends_with(&format!(
            "mutastic: the Java edition at {0} couldn't start: {0}: /lib/libc.so.6: version \
             'GLIBC_2.39' not found\n",
            launcher.display()
        )),
        "{}",
        said(&output)
    );
    assert_eq!(given, None);
    assert!(!shop.join(format!("home/mutastic-{version}")).exists());

    // One that starts, on the JDK mutastic found for it, is run once to start it, then kept and
    // run as it is; scoring low, it ends with 1.
    releases.publish_engine(&version, None, STARTS_ON_ITS_JDK);
    let calls = shop.join("calls");
    let low = || {
        mutastic(&shop, &["run"])
            .env("MUTASTIC_VERSION", &version)
            .env("MUTASTIC_JAVA_RELEASES", &releases.url)
            .env("JAVA_HOME", &releases.jdk)
            .env("CALLS", &calls)
            .env("FAKE_EXIT", "1")
            .output()
            .unwrap()
    };
    let fetched = low();
    assert_eq!(fetched.status.code(), Some(1), "{}", said(&fetched));
    assert!(launcher.is_file());
    assert_eq!(recorded(&calls).unwrap(), ["--version", "run"]);
    std::fs::remove_file(&calls).unwrap();
    let kept = low();
    assert_eq!(kept.status.code(), Some(1), "{}", said(&kept));
    assert_eq!(recorded(&calls).unwrap(), ["run"]);
}

/// A Java edition that starts only on the JDK mutastic gives it, writing each command it's given to
/// `CALLS`, and exiting with `FAKE_EXIT`.
const STARTS_ON_ITS_JDK: &str = "#!/bin/sh\n\
    echo \"$1\" >> \"$CALLS\"\n\
    if [ \"$1\" = --version ]; then\n\
      [ -d \"$MUTASTIC_JAVA_HOME\" ] || { echo 'no JDK' >&2; exit 1; }\n\
      echo 'mutastic 9.9.9'; exit 0\n\
    fi\n\
    exit \"${FAKE_EXIT:-0}\"\n";

/// A release with no SHA256SUMS isn't fetched, for either edition: what's kept and run would be
/// unchecked code. Nothing is kept, and the run says why.
#[cfg(unix)]
#[test]
fn a_release_without_checksums_is_not_fetched() {
    let root = scratch("no-sums");
    let shop = root.join("shop");
    write(&shop.join("pom.xml"), "<project/>");
    let releases = Releases::new(&root, 25);
    let java = format!(
        "{}.{}.9",
        env!("CARGO_PKG_VERSION_MAJOR"),
        env!("CARGO_PKG_VERSION_MINOR")
    );
    releases.publish(&java, None);
    std::fs::remove_file(releases.root.join(format!("download/v{java}/SHA256SUMS"))).unwrap();
    let (output, given) = releases.run(&shop, &["run"], &java);
    assert_eq!(
        (output.status.code(), given),
        (Some(2), None),
        "{}",
        said(&output)
    );
    assert!(
        text(&output.stderr).contains(&format!(
            "the Java edition {java} release has no SHA256SUMS to check its download against"
        )),
        "{}",
        said(&output)
    );
    assert!(!shop.join(format!("home/mutastic-{java}")).exists());

    let target = swift_target().expect("a Unix this test runs on has a Swift edition target");
    let package = root.join("package");
    write(
        &package.join("Package.swift"),
        "// swift-tools-version:6.0\n",
    );
    let swift = publish_swift(&root, &java, target);
    std::fs::remove_file(root.join(format!("swift-releases/download/v{java}/SHA256SUMS"))).unwrap();
    let refused = output_of(
        mutastic(&package, &["run"])
            .env_remove("MUTASTIC_SWIFT_ENGINE")
            .env("MUTASTIC_SWIFT_RELEASES", &swift),
    );
    assert_eq!(refused.status.code(), Some(2), "{}", said(&refused));
    assert!(
        text(&refused.stderr).contains(&format!(
            "the Swift edition {java} release has no SHA256SUMS to check its download against"
        )),
        "{}",
        said(&refused)
    );
    assert!(!package.join(format!("home/swift-{java}")).exists());
}

/// `Cargo.toml` beside `Package.swift` could be either edition's: the person says which.
#[test]
fn a_rust_crate_beside_a_swift_package_is_the_persons_to_choose() {
    let root = scratch("rust-and-swift");
    let both = root.join("both");
    write(&both.join("Cargo.toml"), "[package]\nname = \"both\"\n");
    write(&both.join("Package.swift"), "// swift-tools-version:6.0\n");
    let output = output_of(mutastic(&both, &["run"]).env_remove("MUTASTIC_SWIFT_ENGINE"));
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains(
            "has both Cargo.toml and Package.swift, so either edition could read it: say which \
             with --edition=rust or --edition=swift"
        ),
        "{stderr}"
    );
    let swift =
        output_of(mutastic(&both, &["run", "--edition=swift"]).env_remove("MUTASTIC_SWIFT_ENGINE"));
    assert!(
        text(&swift.stderr).starts_with("mutastic: no Swift edition is installed"),
        "{}",
        said(&swift)
    );
    write(&both.join("pom.xml"), "<project/>");
    let three = output_of(&mut mutastic(&both, &["run"]));
    assert!(
        text(&three.stderr).contains(
            "has Cargo.toml, pom.xml and Package.swift, so any of 3 editions could read it: say \
             which with --edition=rust, --edition=java or --edition=swift"
        ),
        "{}",
        said(&three)
    );
}

/// `init --agents` reads no build, so this edition answers it in any project, a Maven one's too,
/// and never hands it on (decision 76): the notes on stdout and nothing else, written only with
/// `--write`, and found there after.
#[test]
fn init_answers_in_any_project_and_writes_only_when_asked() {
    let root = scratch("init");
    let maven = root.join("shop");
    write(&maven.join("pom.xml"), "<project/>");
    // It reads no mutastic.yaml either: one that doesn't parse stops nothing.
    write(&maven.join("mutastic.yaml"), "threshold: [\n");
    let version = env!("CARGO_PKG_VERSION");
    let notes = mutastic_core::init::notes(version);
    let (printed, given) = forwarded(&root, &maven, &["init", "--agents"], 0);
    assert_eq!(given, None, "the Java edition isn't asked");
    assert_eq!(printed.status.code(), Some(0), "{}", said(&printed));
    assert_eq!(text(&printed.stdout), notes);
    assert_eq!(
        text(&printed.stderr),
        "To add them to AGENTS.md: mutastic init --agents --write\n"
    );
    assert!(!maven.join("AGENTS.md").exists());
    let (written, _) = forwarded(&root, &maven, &["init", "--agents", "--write"], 0);
    assert_eq!(
        text(&written.stdout),
        format!("mutastic: wrote mutastic {version}'s agent notes to AGENTS.md\n"),
        "{}",
        said(&written)
    );
    assert_eq!(
        std::fs::read_to_string(maven.join("AGENTS.md")).unwrap(),
        notes
    );
    let (again, _) = forwarded(&root, &root, &["init", "--agents", "shop"], 0);
    assert_eq!(text(&again.stdout), notes);
    assert_eq!(
        text(&again.stderr),
        "shop/AGENTS.md has these notes already\n"
    );
    let (unasked, _) = forwarded(&root, &maven, &["init"], 0);
    assert_eq!(unasked.status.code(), Some(2), "{}", said(&unasked));
    assert!(text(&unasked.stderr).contains("init needs --agents"));
}

/// `doctor` reads the project, so a Maven one's is the Java edition's (decision 87). Here it says
/// what's broken, a `mutastic.yaml` no run reads, which stops every other command, and fails for
/// it; a project with only things to improve passes.
#[test]
fn doctor_says_what_is_broken_and_hands_on_another_edition_s_project() {
    let root = scratch("doctor");
    let maven = root.join("shop");
    write(&maven.join("pom.xml"), "<project/>");
    let (_, given) = forwarded(&root, &maven, &["doctor"], 0);
    assert_eq!(given, Some(vec!["doctor".to_string()]));

    let cargo = root.join("till");
    write(
        &cargo.join("Cargo.toml"),
        "[package]\nname = \"till\"\nversion = \"0.1.0\"\nedition = \"2021\"\n",
    );
    write(&cargo.join("src/lib.rs"), "");
    let doctor = |args: &[&str]| {
        let line: Vec<&str> = ["doctor"].iter().chain(args).copied().collect();
        output_of(&mut mutastic(&cargo, &line))
    };
    let well = doctor(&[]);
    assert_eq!(well.status.code(), Some(0), "{}", said(&well));
    let stdout = text(&well.stdout);
    // Whole for a person, off a terminal too.
    assert!(
        stdout.ends_with("    Doctor  [PASS] 1 to improve · 5 fine\n"),
        "{stdout}"
    );

    // Each is read as a run reads it: its lines, then the operators and rules files they name.
    for (written, line) in [
        ("threshold: [\n", 1),
        ("operators:\n  - stronge\n", 2),
        ("gate:\n  operators:\n    - stronge\n", 3),
        ("plugins:\n  - gone.yaml\n", 2),
    ] {
        write(&cargo.join("mutastic.yaml"), written);
        let broken = doctor(&["--format=jsonl"]);
        assert_eq!(broken.status.code(), Some(1), "{}", said(&broken));
        let stdout = text(&broken.stdout);
        let place = format!("\"location\":{{\"file\":\"mutastic.yaml\",\"line\":{line}}}");
        assert!(
            stdout.contains("\"check\":\"config-unreadable\"") && stdout.contains(&place),
            "{stdout}"
        );
    }
    assert!(!cargo.join("target").exists(), "it builds nothing");

    let brief = doctor(&["--format=brief"]);
    assert_eq!(brief.status.code(), Some(2), "{}", said(&brief));
    assert!(text(&brief.stderr).contains(
        "doctor takes --format=full, --format=agent or --format=jsonl, not --format=brief"
    ));
    // A variable set for every command names a format for those that have it.
    let set = output_of(mutastic(&cargo, &["doctor"]).env("MUTASTIC_FORMAT", "brief"));
    assert!(
        text(&set.stdout).contains("[FAIL] 1 broken"),
        "{}",
        said(&set)
    );
}

/// With no arguments, where to start, on stderr, exiting 2 (decision 77): not the whole reference.
#[test]
fn no_arguments_say_where_to_start() {
    let root = scratch("start-here");
    let output = output_of(&mut mutastic(&root, &[]));
    assert_eq!(output.status.code(), Some(2), "{}", said(&output));
    assert!(text(&output.stdout).is_empty());
    let stderr = text(&output.stderr);
    assert!(
        stderr.contains("\nStart here:\n  mutastic run "),
        "{stderr}"
    );
    assert!(!stderr.contains("\nUsage:"), "{stderr}");
}
