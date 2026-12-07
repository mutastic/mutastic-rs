//! Running the project's tests: libtest binaries, run by mutastic itself with `--exact`, each in a
//! process of its own, so a mutant that loops forever can be killed.

#![expect(
    clippy::disallowed_methods,
    reason = "runs the project's test binaries, and stops them"
)]

use std::collections::BTreeMap;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use mutastic_core::parts::TestRunner;

use crate::compile::Binary;
use crate::failure::{Code, Failure};
use crate::rust_edition::Rust;

pub use mutastic_core::parts::{Outcome, Switches, Test};

/// libtest's binaries, as the core's run lists and runs them: the switch a run sets is
/// `MUTASTIC_ACTIVE`, with the property tests' settings for a mutant's run, or `MUTASTIC_COVERAGE`
/// for the file the recorders write.
impl TestRunner for Rust {
    type Artifact = Binary;

    fn list(&self, artifacts: &[Binary], cwd: &Path) -> Result<Vec<Test>, Failure> {
        list(artifacts, cwd).map_err(|error| Code::Other.with(error))
    }

    fn run(
        &self,
        artifact: &Binary,
        cwd: &Path,
        tests: &[&str],
        switches: Switches,
        timeout: Duration,
    ) -> Outcome {
        run(artifact, cwd, tests, &switched(switches), timeout)
    }

    /// Run one at a time, libtest says each test as it starts, `test NAME ... `, so the one
    /// running is the last it named: stopped at its own limit, once the run is past the floor.
    fn run_each(
        &self,
        artifact: &Binary,
        cwd: &Path,
        tests: &[&str],
        switches: Switches,
        timeout: Duration,
        each: &BTreeMap<String, Duration>,
    ) -> Outcome {
        let env = switched(switches);
        let floor = mutastic_core::limits::FLOOR;
        run_watched(artifact, cwd, tests, &env, (timeout, each, floor))
    }
}

/// What a run sets for `switches`: the mutant alone on a mutant's run, so its property tests
/// shrink as in every other run (`crate::properties`).
fn switched(switches: Switches) -> Vec<(&'static str, String)> {
    match switches {
        Switches::Off => Vec::new(),
        Switches::Live(ordinal) => vec![("MUTASTIC_ACTIVE", ordinal.to_string())],
        Switches::Recording(file) => vec![("MUTASTIC_COVERAGE", file.display().to_string())],
    }
}

/// Every test in the binaries that isn't `#[ignore]`d.
pub fn list(binaries: &[Binary], cwd: &Path) -> Result<Vec<Test>, String> {
    let mut tests = Vec::new();
    for (index, binary) in binaries.iter().enumerate() {
        let ignored = listed(binary, cwd, &["--ignored"])?;
        for name in listed(binary, cwd, &[])? {
            if ignored.contains(&name) || is_probe(&name) {
                continue;
            }
            tests.push(Test {
                artifact: index,
                display: shown(binary, &name),
                name,
            });
        }
    }
    Ok(tests)
}

pub use mutastic_core::gate::Names;

/// Every test the binaries hold, by the name a run shows, as libtest lists them: each `#[case]`,
/// test-case row and matrix cell is a test of its own. Mutastic's probes aren't the project's.
pub fn names_of(binaries: &[Binary], cwd: &Path) -> Result<Names, String> {
    let mut names = Names::default();
    for binary in binaries {
        let ignored = listed(binary, cwd, &["--ignored"])?;
        for name in listed(binary, cwd, &[])? {
            if is_probe(&name) {
                continue;
            }
            let shown = shown(binary, &name);
            if ignored.contains(&name) {
                names.ignored.insert(shown);
            } else {
                names.run.insert(shown);
            }
        }
    }
    Ok(names)
}

/// The tests one binary lists, by libtest's name, with `extra` arguments (`--ignored`).
fn listed(binary: &Binary, cwd: &Path, extra: &[&str]) -> Result<Vec<String>, String> {
    let mut command = Command::new(&binary.path);
    crate::instrumented::leave_out(&mut command);
    let output = command
        .args(["--list", "--format=terse"])
        .args(extra)
        .current_dir(cwd)
        .output()
        .map_err(|error| format!("couldn't list {}: {error}", binary.path.display()))?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_suffix(": test"))
        .map(str::to_string)
        .collect())
}

/// The name a run shows: libtest's for the library's tests, with the target for the others.
fn shown(binary: &Binary, name: &str) -> String {
    if binary.kind == "lib" {
        name.to_string()
    } else {
        format!("{}::{name}", binary.target)
    }
}

/// Whether a test is one of mutastic's probes, which it builds beside a function to call it: not
/// one of the project's tests.
pub fn is_probe(name: &str) -> bool {
    name.rsplit("::")
        .next()
        .is_some_and(|last| last.starts_with(crate::sites::callable::PROBE))
}

/// The probes in the binaries, by libtest's name, with the binary each is in.
pub fn probes(binaries: &[Binary], cwd: &Path) -> std::collections::BTreeMap<String, usize> {
    let mut found = std::collections::BTreeMap::new();
    for (index, binary) in binaries.iter().enumerate() {
        let mut command = Command::new(&binary.path);
        crate::instrumented::leave_out(&mut command);
        let Ok(output) = command
            .args(["--list", "--format=terse"])
            .current_dir(cwd)
            .output()
        else {
            continue;
        };
        for line in String::from_utf8_lossy(&output.stdout).lines() {
            if let Some(name) = line.strip_suffix(": test").filter(|name| is_probe(name)) {
                found.entry(name.to_string()).or_insert(index);
            }
        }
    }
    found
}

/// Runs the named tests of one binary, with `env` set, killing it after `timeout`.
pub fn run(
    binary: &Binary,
    cwd: &Path,
    names: &[&str],
    env: &[(&str, String)],
    timeout: Duration,
) -> Outcome {
    run_watched(
        binary,
        cwd,
        names,
        env,
        (timeout, &BTreeMap::new(), Duration::ZERO),
    )
}

/// The process that runs the named tests of one binary, with `env` set: every test process of a
/// run, the coverage pass's, the baseline's and each mutant's, is this one.
fn test_process(binary: &Binary, cwd: &Path, names: &[&str], env: &[(&str, String)]) -> Command {
    let mut command = Command::new(&binary.path);
    crate::instrumented::leave_out(&mut command);
    command
        .arg("--exact")
        .args(names)
        .current_dir(cwd)
        // What cargo sets when it runs a test binary: the copy's package, and its CARGO_PKG_*.
        .env("CARGO_MANIFEST_DIR", cwd)
        .env("CARGO_MANIFEST_PATH", cwd.join("Cargo.toml"))
        .envs(binary.env.iter().map(|(name, value)| (name, value)))
        .env("MUTASTIC", "1")
        .env_remove("MUTASTIC_ACTIVE")
        .env_remove("MUTASTIC_COVERAGE")
        .env("RUST_BACKTRACE", "0")
        .envs(crate::properties::EVERY_RUN)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // The same cases in every run, unless the person picked a seed: drawn afresh, a property's
    // cases would make a mutant caught in one run and missed in the next.
    command.envs(crate::properties::seeds());
    for (key, value) in env {
        command.env(key, value);
    }
    command
}

/// [`run`], killing it too when the test running has run longer than its limit in `each`, once the
/// run is past `floor` ([`FLOOR`](mutastic_core::limits::FLOOR) for a mutant's tests).
fn run_watched(
    binary: &Binary,
    cwd: &Path,
    names: &[&str],
    env: &[(&str, String)],
    (timeout, each, floor): (Duration, &BTreeMap<String, Duration>, Duration),
) -> Outcome {
    let started = Instant::now();
    let temp = RunTemp::create();
    let mut command = test_process(binary, cwd, names, env);
    if let Some(temp) = &temp {
        temp.set_on(&mut command);
    }
    let Ok(mut child) = command.spawn() else {
        return Outcome {
            passed: false,
            timed_out: false,
            failures: Vec::new(),
            failure: Some("couldn't start".into()),
            took: started.elapsed(),
            stdout: String::new(),
            stderr: String::new(),
            signal: None,
            exited: None,
            started: 0,
        };
    };
    let (printed, reader) = read_shared(child.stdout.take());
    let errors = read_all(child.stderr.take());
    let mut running = Running::new(each, floor, names, crate::limits::test_threads());
    let mut pause = Duration::from_micros(200);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() > timeout || running.over(&printed, started) => {
                kill_tree(&mut child);
                let _ = child.wait();
                break None;
            }
            Ok(None) => {
                std::thread::sleep(pause);
                pause = (pause * 2).min(Duration::from_millis(5));
            }
            Err(_) => break None,
        }
    };
    let took = started.elapsed();
    let _ = reader.join();
    let text = String::from_utf8_lossy(&printed.lock().unwrap_or_else(PoisonError::into_inner))
        .into_owned();
    let stderr = errors.join().unwrap_or_default();
    drop(temp);
    let Some(status) = status else {
        return Outcome {
            passed: false,
            timed_out: true,
            failures: Vec::new(),
            failure: None,
            took,
            started: started_in(&text),
            stdout: text,
            stderr,
            signal: None,
            exited: None,
        };
    };
    let failures: Vec<String> = text
        .lines()
        .filter_map(|line| {
            line.strip_prefix("test ")
                .and_then(|rest| rest.strip_suffix(" ... FAILED"))
                .map(str::to_string)
        })
        .collect();
    let failed = failures.first().cloned();
    let exited = exited(&status, &text);
    let failure = if status.success() {
        None
    } else if failed.is_some() {
        Some("panic".into())
    } else {
        Some("crash".into())
    };
    Outcome {
        passed: status.success(),
        timed_out: false,
        failures,
        failure,
        took,
        started: started_in(&text),
        stdout: text,
        stderr,
        signal: signal_of(&status),
        exited,
    }
}

/// How many tests libtest said it started, by its `running 2 tests` line: none when it never got
/// to say.
fn started_in(stdout: &str) -> usize {
    stdout
        .lines()
        .filter_map(|line| line.strip_prefix("running "))
        .filter_map(|rest| rest.strip_suffix(" tests").or(rest.strip_suffix(" test")))
        .filter_map(|count| count.parse::<usize>().ok())
        .sum()
}

/// The status a test process exited with, when it ended before libtest's `test result:` line:
/// not by a signal, so by an exit some code a test ran called. Status 0 too, which `cargo test`
/// reads as a pass, though no test after it ran.
fn exited(status: &std::process::ExitStatus, stdout: &str) -> Option<i32> {
    if signal_of(status).is_some() || stdout.lines().any(|line| line.starts_with("test result:")) {
        return None;
    }
    status.code()
}

/// The test that was running when the process exited, from a run with `--test-threads=1`, which
/// says `test <name> ... ` as each starts and its result as it ends.
pub fn running(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .last()
        .and_then(|line| line.strip_prefix("test "))
        .and_then(|rest| rest.strip_suffix(" ... "))
        .map(str::to_string)
}

/// A test process's own temporary directory, empty when it starts and deleted once it has ended.
/// Tests share the system's otherwise, and a file one mutant's tests leave there (a mutant that
/// removes the `remove_file`) is still there for the next mutant's: a test that reads it back can
/// pass on a mutant that never wrote it. So every process, the coverage pass's too, starts with
/// nothing there, and leaves nothing behind on the machine.
struct RunTemp(std::path::PathBuf);

/// How many test processes this run has started, to name each one's temporary directory.
static RUNS: AtomicUsize = AtomicUsize::new(0);

impl RunTemp {
    /// A new, empty directory, or none if it can't be made: the tests then share the system's, as
    /// they do under `cargo test`.
    fn create() -> Option<RunTemp> {
        let run = RUNS.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("mutastic-test-{}-{run}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).ok().map(|()| RunTemp(dir))
    }

    /// Makes it the process's temporary directory: `TMPDIR`, which `std::env::temp_dir()` and the
    /// `tempfile` crate read, and on Windows `TMP` and `TEMP`, which they read there. It's made
    /// inside the temporary directory mutastic itself was given, so a `TMPDIR` set for the run
    /// still decides the disk.
    fn set_on(&self, command: &mut Command) {
        command.env("TMPDIR", &self.0);
        if cfg!(windows) {
            command.env("TMP", &self.0).env("TEMP", &self.0);
        }
    }
}

impl Drop for RunTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Stops a test process that ran out of time, with every process it started. A test can start a
/// build or a server of its own, and a mutant can make one run on: left running, it would take
/// memory and cores from the next mutants' tests, a build of a big crate gigabytes of it.
#[cfg(unix)]
fn kill_tree(child: &mut std::process::Child) {
    let descendants = descendants(child.id());
    let _ = child.kill();
    if !descendants.is_empty() {
        let _ = Command::new("kill")
            .arg("-KILL")
            .args(descendants.iter().map(u32::to_string))
            .stderr(Stdio::null())
            .status();
    }
}

#[cfg(windows)]
fn kill_tree(child: &mut std::process::Child) {
    let _ = Command::new("taskkill")
        .args(["/T", "/F", "/PID", &child.id().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

#[cfg(not(any(unix, windows)))]
fn kill_tree(child: &mut std::process::Child) {
    let _ = child.kill();
}

/// The processes `pid` started, and theirs, from `ps`: none if it can't be asked.
#[cfg(unix)]
fn descendants(pid: u32) -> Vec<u32> {
    let Ok(output) = Command::new("ps")
        .args(["-A", "-o", "pid=,ppid="])
        .stderr(Stdio::null())
        .output()
    else {
        return Vec::new();
    };
    let pairs: Vec<(u32, u32)> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace();
            Some((words.next()?.parse().ok()?, words.next()?.parse().ok()?))
        })
        .collect();
    let mut found = vec![pid];
    let mut next = 0;
    while let Some(&parent) = found.get(next) {
        found.extend(
            pairs
                .iter()
                .filter(|&&(_, ppid)| ppid == parent)
                .map(|&(child, _)| child),
        );
        next += 1;
    }
    found.split_off(1)
}

/// The tests running in a run, and since when, to stop one at its own limit. One at a time,
/// libtest says each test as it starts, `test NAME ... `. Side by side it says a test only as it
/// finishes, but starts them in name order: as many as it has threads, then the next as each
/// finishes. So from the results it has printed, the tests running, and since when, follow.
struct Running<'a> {
    each: &'a BTreeMap<String, Duration>,
    /// No test is stopped before the run has gone on this long.
    floor: Duration,
    /// One at a time: the test running, by the line that started it, and since when.
    test: Option<(String, Instant)>,
    /// Side by side: the tests in the order libtest starts them, and how many run at once; none
    /// one at a time.
    order: Option<(Vec<String>, usize)>,
    /// Side by side: when each test started, by its place in `order`, as far as any has, and
    /// whether it has finished.
    since: Vec<(Instant, bool)>,
    /// How much of what libtest printed has been read, in whole lines.
    read: usize,
    /// A result the order doesn't explain: this run keeps to its own limit.
    lost: bool,
}

impl<'a> Running<'a> {
    /// For a run of `names`, on `threads` threads unless the names say one at a time.
    fn new(
        each: &'a BTreeMap<String, Duration>,
        floor: Duration,
        names: &[&str],
        threads: usize,
    ) -> Self {
        let one_at_a_time = threads <= 1 || names.contains(&"--test-threads=1");
        let tests: Vec<String> = names
            .iter()
            .filter(|name| !name.starts_with("--"))
            .map(|name| (*name).to_owned())
            .collect();
        // libtest's own tests are listed in name order; a harness that lists them otherwise may
        // start them otherwise too, so its order isn't followed.
        let in_name_order = tests.is_sorted();
        let order = (!one_at_a_time && !each.is_empty()).then(|| {
            let mut tests = tests;
            tests.dedup();
            (tests, threads)
        });
        Running {
            each,
            floor,
            test: None,
            order,
            since: Vec::new(),
            read: 0,
            lost: !in_name_order,
        }
    }

    /// Whether a test running now, as `printed` says, has run past its limit, once the run that
    /// `started` is past the floor.
    fn over(&mut self, printed: &Mutex<Vec<u8>>, started: Instant) -> bool {
        if self.each.is_empty() {
            return false;
        }
        let printed = printed.lock().unwrap_or_else(PoisonError::into_inner);
        if self.order.is_some() {
            self.follow(&printed);
            drop(printed);
            return !self.lost && started.elapsed() >= self.floor && self.side_by_side_over();
        }
        let now = started_last(&printed);
        drop(printed);
        match (now, &self.test) {
            (None, _) => self.test = None,
            (Some(name), Some((running, _))) if *running == name => {}
            (Some(name), _) => self.test = Some((name, Instant::now())),
        }
        let Some((name, since)) = &self.test else {
            return false;
        };
        started.elapsed() >= self.floor
            && self
                .each
                .get(name)
                .is_some_and(|limit| since.elapsed() > *limit)
    }

    /// Reads the whole lines printed since the last look: `running N tests` starts the first
    /// tests, as many as run at once, and each result starts the next.
    fn follow(&mut self, printed: &[u8]) {
        let Some((order, threads)) = &self.order else {
            return;
        };
        let Some(end) = printed.iter().rposition(|&byte| byte == b'\n') else {
            return;
        };
        if end < self.read {
            return;
        }
        let lines = String::from_utf8_lossy(&printed[self.read..=end]).into_owned();
        self.read = end + 1;
        let now = Instant::now();
        for line in lines.lines() {
            if line.starts_with("running ") && self.since.is_empty() {
                self.since = vec![(now, false); (*threads).min(order.len())];
            } else if let Some(name) = finished(line) {
                match order.iter().position(|test| test == name) {
                    Some(at) if at < self.since.len() && !self.since[at].1 => {
                        self.since[at].1 = true;
                        if self.since.len() < order.len() {
                            self.since.push((now, false));
                        }
                    }
                    _ => self.lost = true,
                }
            }
        }
    }

    /// Side by side, whether a test started and unfinished has run past its own limit.
    fn side_by_side_over(&self) -> bool {
        let Some((order, _)) = &self.order else {
            return false;
        };
        self.since.iter().zip(order).any(|(&(since, done), name)| {
            !done
                && self
                    .each
                    .get(name)
                    .is_some_and(|limit| since.elapsed() > *limit)
        })
    }
}

/// The test a line of libtest's says finished, `test NAME ... ok`: none for any other line, such
/// as `test NAME has been running for over 60 seconds`.
fn finished(line: &str) -> Option<&str> {
    let (name, result) = line.strip_prefix("test ")?.split_once(" ... ")?;
    (!result.is_empty()).then_some(name)
}

/// The test libtest started last and hasn't finished: the last line, `test NAME ... `, with no
/// result after it yet. Only the last line is read, as it's asked again and again while a run goes.
fn started_last(printed: &[u8]) -> Option<String> {
    let last = printed
        .iter()
        .rposition(|&byte| byte == b'\n')
        .map_or(printed, |at| &printed[at + 1..]);
    let last = String::from_utf8_lossy(last);
    last.strip_prefix("test ")
        .and_then(|rest| rest.strip_suffix(" ... "))
        .map(str::to_string)
}

/// What `stream` prints, as it prints it, for [`Running`] to read while the run goes on.
fn read_shared(
    stream: Option<impl Read + Send + 'static>,
) -> (Arc<Mutex<Vec<u8>>>, std::thread::JoinHandle<()>) {
    let printed = Arc::new(Mutex::new(Vec::new()));
    let kept = printed.clone();
    let reader = std::thread::spawn(move || {
        let Some(mut stream) = stream else {
            return;
        };
        let mut chunk = [0; 8192];
        while let Ok(read) = stream.read(&mut chunk) {
            if read == 0 {
                break;
            }
            kept.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .extend_from_slice(&chunk[..read]);
        }
    });
    (printed, reader)
}

fn read_all(stream: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut text = String::new();
        if let Some(mut stream) = stream {
            let _ = stream.read_to_string(&mut text);
        }
        text
    })
}

#[cfg(unix)]
fn signal_of(status: &std::process::ExitStatus) -> Option<i32> {
    std::os::unix::process::ExitStatusExt::signal(status)
}

/// Windows has no signals: a crash ends the process with an exception's status instead. Each is
/// named as the signal the same crash raises elsewhere, so the card reads the same on every
/// platform: Rust's abort (a failed `unsafe` precondition, a panic in a panic, a stack overflow)
/// ends it with `STATUS_STACK_BUFFER_OVERRUN`, which is `SIGABRT` elsewhere.
#[cfg(windows)]
fn signal_of(status: &std::process::ExitStatus) -> Option<i32> {
    windows_signal(status.code()?)
}

#[cfg(any(windows, test))]
fn windows_signal(code: i32) -> Option<i32> {
    // The status is an NTSTATUS, an unsigned code that `code()` gives as an `i32`.
    match code.cast_unsigned() {
        0xC000_0409 | 0xC000_00FD => Some(6), // fast fail (abort), stack overflow
        0xC000_0005 => Some(11),              // access violation
        0xC000_001D | 0xC000_0096 => Some(4), // illegal and privileged instruction
        0xC000_0094 | 0xC000_0095 => Some(8), // integer divide by zero and overflow
        0x8000_0003 => Some(5),               // breakpoint
        _ => None,
    }
}

#[cfg(not(any(unix, windows)))]
fn signal_of(_: &std::process::ExitStatus) -> Option<i32> {
    None
}

/// `SIGABRT` for 6: the names of the signals a crashing test dies by.
pub fn signal_name(signal: i32) -> String {
    let name = match signal {
        4 => "SIGILL",
        5 => "SIGTRAP",
        6 => "SIGABRT",
        8 => "SIGFPE",
        9 => "SIGKILL",
        11 => "SIGSEGV",
        #[cfg(target_os = "linux")]
        7 => "SIGBUS",
        #[cfg(not(target_os = "linux"))]
        10 => "SIGBUS",
        _ => return format!("signal {signal}"),
    };
    name.to_string()
}

/// The message of a panic the language raises itself, `attempt to subtract with overflow`, when
/// that's how the tests failed.
pub fn language_panic(output: &str) -> Option<String> {
    output
        .lines()
        .map(str::trim)
        .find(|line| {
            (line.starts_with("attempt to ")
                && (line.contains("overflow") || line.contains("zero")))
                || line.starts_with("index out of bounds")
        })
        .map(str::to_string)
}

/// Whether a test failed on an assertion of its own: `assert!`'s `assertion failed: ..`, or
/// `assert_eq!`'s ``assertion `left == right` failed``, rather than a panic in the code it ran.
pub fn assertion_failed(output: &str) -> bool {
    output
        .lines()
        .map(str::trim)
        .any(|line| line.starts_with("assertion failed") || line.starts_with("assertion `"))
}

pub use mutastic_core::engine::{parallel, parallel_on};

#[cfg(test)]
mod tests {
    use super::*;

    /// `run`, again while the script it runs couldn't start. Writing an executable while another
    /// test's thread forks lets that child inherit the open file until it execs, and running the
    /// file then fails with ETXTBSY; a moment later it's free. It says nothing of the run.
    #[cfg(unix)]
    fn once_free(mut run: impl FnMut() -> Outcome) -> Outcome {
        let mut outcome = run();
        for _ in 0..20 {
            if outcome.failure.as_deref() != Some("couldn't start") {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            outcome = run();
        }
        outcome
    }

    /// No run turns a framework's shrinking off, and a mutant's run sets nothing of its own: a
    /// test can check what a failure shrank to, and with shrinking off on a mutant's run alone such
    /// a test catches every mutant it reaches, as the false-catch guard's run of the unmutated code
    /// shrinks and passes. proptastic's is turned on, in every run alike.
    #[test]
    fn no_run_turns_a_frameworks_shrinking_off() {
        assert_eq!(
            switched(Switches::Live(3)),
            vec![("MUTASTIC_ACTIVE", "3".to_string())]
        );
        let shrinking: Vec<_> = crate::properties::EVERY_RUN
            .into_iter()
            .filter(|(key, _)| key.contains("SHRINK"))
            .collect();
        assert_eq!(shrinking, [("PROPTASTIC_SHRINK", "true")]);
    }

    /// Every test process runs proptastic's `local` profile on its own tries and certainty, with
    /// no time budget, shrinking on and no check of which values mattered, however the person's
    /// shell or CI sets them, and after the package's own variables: the search that judges a
    /// mutant is the same in every run.
    #[test]
    fn every_test_process_runs_proptastics_local_profile() {
        let theirs = [
            ("PROPTASTIC_PROFILE", "nightly"),
            ("PROPTASTIC_TRIES", "5000"),
            ("PROPTASTIC_BUDGET", "1ms"),
            ("PROPTASTIC_CERTAINTY", "0.05"),
            ("PROPTASTIC_SHRINK", "false"),
            ("PROPTASTIC_REDRAWS", "40"),
        ];
        let binary = Binary {
            target: "props".into(),
            kind: "test".into(),
            path: "props".into(),
            env: theirs
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        };
        let switched = switched(Switches::Live(3));
        let process = test_process(&binary, Path::new("."), &["a"], &switched);
        let given: BTreeMap<String, Option<String>> = process
            .get_envs()
            .map(|(key, value)| {
                let value = value.map(|value| value.to_string_lossy().into_owned());
                (key.to_string_lossy().into_owned(), value)
            })
            .collect();
        let of = |key: &str| given.get(key).cloned().flatten();
        assert_eq!(of("PROPTASTIC_PROFILE").as_deref(), Some("local"));
        assert_eq!(of("PROPTASTIC_TRIES").as_deref(), Some(""));
        assert_eq!(of("PROPTASTIC_BUDGET").as_deref(), Some(""));
        assert_eq!(of("PROPTASTIC_CERTAINTY").as_deref(), Some(""));
        assert_eq!(of("PROPTASTIC_SHRINK").as_deref(), Some("true"));
        assert_eq!(of("PROPTASTIC_REDRAWS").as_deref(), Some("0"));
        assert_eq!(of("MUTASTIC_ACTIVE").as_deref(), Some("3"));
    }

    /// libtest's own count of the tests it started, and none when it ran nothing.
    #[test]
    fn the_tests_started_are_libtests_count() {
        assert_eq!(
            started_in("\nrunning 2 tests\ntest a ... ok\ntest b ... ok\n"),
            2
        );
        assert_eq!(started_in("\nrunning 1 test\ntest a ... FAILED\n"), 1);
        assert_eq!(started_in("\nrunning 0 tests\n\ntest result: ok.\n"), 0);
        assert_eq!(started_in(""), 0);
        assert!(Outcome::default().none_started(1));
    }

    /// A test's own `assert!` or `assert_eq!` is an assertion; a panic in the code it ran isn't.
    #[test]
    fn an_assertion_is_told_from_a_panic_in_the_code() {
        let failed = |message: &str| {
            format!("---- tests::t stdout ----\n\nthread 'tests::t' panicked at src/lib.rs:9:9:\n{message}\n")
        };
        assert!(assertion_failed(&failed(
            "assertion `left == right` failed\n  left: 1\n right: 2"
        )));
        assert!(assertion_failed(&failed("assertion failed: x > 0")));
        assert!(!assertion_failed(&failed(
            "attempt to subtract with overflow"
        )));
        assert!(!assertion_failed(&failed(
            "called `Option::unwrap()` on a `None` value"
        )));
    }

    /// A worker's panic isn't a shorter result: every item comes back, or the panic does.
    #[test]
    #[should_panic(expected = "the third")]
    fn a_workers_panic_is_raised_not_dropped() {
        let items: Vec<usize> = (0..8).collect();
        let _ = parallel(&items, 3, |&item| {
            assert!(item != 2, "the third");
            item
        });
    }

    #[test]
    fn every_item_comes_back_in_order() {
        let items: Vec<usize> = (0..50).collect();
        assert_eq!(
            parallel(&items, 4, |&item| item * 2),
            (0..50).map(|i| i * 2).collect::<Vec<_>>()
        );
    }

    /// A test process stopped for time takes the processes it started with it.
    #[cfg(unix)]
    #[test]
    fn a_stopped_test_takes_what_it_started_with_it() {
        let mut child = Command::new("sh")
            .args(["-c", "sleep 300 & echo $!; wait"])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut line = String::new();
        std::io::BufRead::read_line(
            &mut std::io::BufReader::new(child.stdout.take().unwrap()),
            &mut line,
        )
        .unwrap();
        let sleeper: u32 = line.trim().parse().unwrap();
        assert_eq!(descendants(child.id()), [sleeper]);
        kill_tree(&mut child);
        let _ = child.wait();
        let alive = || {
            Command::new("kill")
                .args(["-0", &sleeper.to_string()])
                .stderr(Stdio::null())
                .status()
                .unwrap()
                .success()
        };
        let until = Instant::now() + Duration::from_secs(10);
        while alive() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(!alive(), "the sleep {sleeper} still runs");
    }

    /// Of what libtest has printed, the test running is the last line's, `test NAME ... ` with no
    /// result yet; a line ended, or a result, is none.
    #[test]
    fn the_test_running_is_the_last_one_started_and_unfinished() {
        let started = |text: &str| started_last(text.as_bytes());
        assert_eq!(
            started("\nrunning 2 tests\ntest tests::a ... ok\ntest tests::b ... ").as_deref(),
            Some("tests::b")
        );
        assert_eq!(started("test tests::a ... ok\n"), None);
        assert_eq!(started("test tests::a ... ok"), None);
        assert_eq!(started("test tests::a ... "), Some("tests::a".into()));
        assert_eq!(started(""), None);
    }

    /// One at a time, a test that runs past its own limit is stopped there and the run timed out,
    /// long before the group's limit; a test without a limit of its own keeps to the group's.
    #[cfg(unix)]
    #[test]
    fn a_test_past_its_own_limit_is_stopped() {
        let dir = std::env::temp_dir().join(format!("mutastic-run-each-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("hangs.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\nprintf '\\nrunning 2 tests\\ntest a ... ok\\ntest b ... '\nexec sleep 300\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let binary = Binary {
            target: "hangs".into(),
            kind: "test".into(),
            path: script,
            env: Vec::new(),
        };
        let watched = |each: &BTreeMap<String, Duration>| {
            let started = Instant::now();
            let limits = (Duration::from_secs(3), each, Duration::ZERO);
            let outcome = once_free(|| run_watched(&binary, &dir, &["a", "b"], &[], limits));
            (outcome, started.elapsed())
        };
        let own = BTreeMap::from([("b".to_owned(), Duration::from_millis(200))]);
        let (stopped, took) = watched(&own);
        assert!(stopped.timed_out, "{stopped:?}");
        assert!(took < Duration::from_secs(2), "{took:?}");
        let (waited, took) = watched(&BTreeMap::from([("a".to_owned(), Duration::ZERO)]));
        assert!(waited.timed_out, "{waited:?}");
        assert!(took >= Duration::from_secs(3), "{took:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A test binary sees what cargo sets when it runs one: the copy's package, by its directory
    /// and its manifest, and the package's own `CARGO_PKG_*`.
    #[cfg(unix)]
    #[test]
    fn a_test_binary_sees_what_cargo_sets_for_it() {
        let dir = std::env::temp_dir().join(format!("mutastic-run-cargo-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("says.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\necho \"$CARGO_PKG_NAME $CARGO_PKG_VERSION $CARGO_MANIFEST_PATH\"\n",
        )
        .unwrap();
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let package = serde_json::json!({"name": "lists", "version": "0.1.0"});
        let binary = Binary {
            target: "lists".into(),
            kind: "lib".into(),
            path: script,
            env: crate::cargo_env::of(&package),
        };
        let outcome = once_free(|| run(&binary, &dir, &[], &[], Duration::from_secs(10)));
        let manifest = dir.join("Cargo.toml");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(
            outcome.stdout.trim(),
            format!("lists 0.1.0 {}", manifest.display())
        );
    }

    /// Side by side, libtest starts as many tests as it has threads, in name order, and the next
    /// as each finishes: a test that started and hasn't finished is stopped at its own limit, one
    /// not yet started isn't, and a result the order doesn't explain keeps the run to its limit.
    #[test]
    fn side_by_side_the_tests_running_follow_from_the_results() {
        // Long enough that the checks before a sleep come well within it on a busy machine.
        let limit = Duration::from_millis(500);
        let each: BTreeMap<String, Duration> = ["a", "b", "c", "d"]
            .into_iter()
            .map(|name| (name.to_owned(), limit))
            .collect();
        let started = Instant::now();
        let printed = |text: &str| Mutex::new(text.as_bytes().to_vec());
        let past = |running: &mut Running<'_>, text: &str| {
            let printed = printed(text);
            running.over(&printed, started)
        };
        let names = ["a", "b", "c", "d"];

        // a and b start; a finishes, so c starts; b and c run on.
        let mut running = Running::new(&each, Duration::ZERO, &names, 2);
        let text = "\nrunning 4 tests\n";
        assert!(!past(&mut running, text));
        let text = "\nrunning 4 tests\ntest a ... ok\n";
        assert!(!past(&mut running, text));
        let starts: Vec<bool> = running.since.iter().map(|&(_, done)| done).collect();
        assert_eq!(
            starts,
            [true, false, false],
            "a done, b and c running, d waiting"
        );
        // b finishes in time, and c has only just started: neither is past its own.
        let text = "\nrunning 4 tests\ntest a ... ok\ntest b ... ok\n";
        assert!(!past(&mut running, text));
        // d started as b finished; once their limits pass, the run is past.
        std::thread::sleep(limit * 3 / 2);
        assert!(
            past(&mut running, text),
            "c and d ran past their own limits"
        );

        // Not before the floor.
        let mut running = Running::new(&each, Duration::from_secs(60), &names, 2);
        std::thread::sleep(limit * 3 / 2);
        assert!(!past(&mut running, "\nrunning 4 tests\n"));

        // A result for a test that can't have started yet: lost, the run keeps to its limit.
        let mut running = Running::new(&each, Duration::ZERO, &names, 2);
        let text = "\nrunning 4 tests\ntest d ... ok\n";
        std::thread::sleep(limit * 3 / 2);
        assert!(!past(&mut running, text));
        assert!(running.lost);

        // Names not in name order: a harness that may start them otherwise isn't followed.
        let mut running = Running::new(&each, Duration::ZERO, &["b", "a"], 2);
        std::thread::sleep(limit * 3 / 2);
        assert!(!past(&mut running, "\nrunning 2 tests\n"));
    }

    /// Of libtest's lines, a result names the test that finished; a warning that one has run
    /// long, or a start with no result yet, doesn't.
    #[test]
    fn a_result_line_names_the_test_that_finished() {
        assert_eq!(finished("test tests::a ... ok"), Some("tests::a"));
        assert_eq!(finished("test tests::a ... FAILED"), Some("tests::a"));
        assert_eq!(
            finished("test tests::a ... ignored, slow"),
            Some("tests::a")
        );
        assert_eq!(finished("test tests::a ... "), None);
        assert_eq!(
            finished("test tests::a has been running for over 60 seconds"),
            None
        );
        assert_eq!(finished("running 2 tests"), None);
    }

    /// Run one at a time, libtest says each test as it starts: the last, with no result after it,
    /// is the one whose code exited.
    #[test]
    fn the_test_running_at_an_exit_is_the_last_one_started() {
        let stdout = "\nrunning 3 tests\ntest tests::a ... ok\ntest tests::b ... ";
        assert_eq!(running(stdout).as_deref(), Some("tests::b"));
        assert_eq!(running("\nrunning 1 test\ntest tests::a ... ok\n"), None);
    }

    /// A Windows crash is named as the same crash is elsewhere: Rust's abort as `SIGABRT`.
    #[test]
    fn a_windows_crash_is_named_as_its_signal_elsewhere() {
        let named = |code: u32| windows_signal(code.cast_signed()).map(signal_name);
        assert_eq!(named(0xC000_0409).as_deref(), Some("SIGABRT"));
        assert_eq!(named(0xC000_00FD).as_deref(), Some("SIGABRT"));
        assert_eq!(named(0xC000_0005).as_deref(), Some("SIGSEGV"));
        assert_eq!(named(0xC000_001D).as_deref(), Some("SIGILL"));
        assert_eq!(named(0xC000_0094).as_deref(), Some("SIGFPE"));
        assert_eq!(named(0x8000_0003).as_deref(), Some("SIGTRAP"));
        assert_eq!(named(101), None, "a test harness's own exit isn't a crash");
    }
}
