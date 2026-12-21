//! The tests here that start a process or wait on the clock: the end-to-end tier, which the
//! unit tier skips (`cargo xtask tiers`).

use super::*;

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

/// A test "binary", a script that leaves a `sleep` running with the run's stdout and stderr, out
/// of the tree a kill reaches (its parent, a subshell, has ended), then does `then`. The sleep's
/// pid is in `sleeper` once the script has run.
#[cfg(unix)]
fn leaves_a_sleeper(name: &str, then: &str) -> (Binary, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("mutastic-run-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let script = dir.join("leaves.sh");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '\\nrunning 1 test\\ntest a ... '\n\
             ( sleep 60 & echo $! > sleeper )\n{then}\n"
        ),
    )
    .unwrap();
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let binary = Binary {
        target: name.into(),
        kind: "test".into(),
        path: script,
        env: Vec::new(),
    };
    (binary, dir)
}

/// Ends the sleep a [`leaves_a_sleeper`] script left, and its directory.
#[cfg(unix)]
fn clear_sleeper(dir: &Path) {
    if let Ok(pid) = std::fs::read_to_string(dir.join("sleeper")) {
        let _ = Command::new("kill")
            .args(["-KILL", pid.trim()])
            .stderr(Stdio::null())
            .status();
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A test process that ends, its test passed, while a process it started runs on with its stdout
/// and stderr: the run ends with the test process, passed, with what it printed, and doesn't wait
/// on the pipes the other still holds. It waited for as long as that ran, forever for a process
/// that never ends, so the mutant past it never started.
#[cfg(unix)]
#[test]
fn a_run_ends_with_its_process_not_with_what_it_left() {
    let (binary, dir) = leaves_a_sleeper(
        "ends",
        "printf 'ok\\n\\ntest result: ok. 1 passed\\n'\nexit 0",
    );
    let started = Instant::now();
    let outcome = once_free(|| run(&binary, &dir, &["a"], &[], Duration::from_secs(30)));
    let took = started.elapsed();
    clear_sleeper(&dir);
    assert!(outcome.passed && !outcome.timed_out, "{outcome:?}");
    assert!(outcome.stdout.contains("test result: ok."), "{outcome:?}");
    assert!(
        took < Duration::from_secs(15),
        "waited {took:?} on the sleep"
    );
}

/// The same for a test process stopped for time: the run ends timed out at its limit, not when
/// a process that escaped the kill lets go of the pipes.
#[cfg(unix)]
#[test]
fn a_stopped_run_ends_at_its_limit_not_with_what_escaped() {
    let (binary, dir) = leaves_a_sleeper("stops", "exec sleep 300");
    let started = Instant::now();
    let outcome = once_free(|| run(&binary, &dir, &["a"], &[], Duration::from_secs(1)));
    let took = started.elapsed();
    clear_sleeper(&dir);
    assert!(outcome.timed_out && !outcome.passed, "{outcome:?}");
    assert!(outcome.stdout.contains("test a ... "), "{outcome:?}");
    assert!(
        took < Duration::from_secs(15),
        "waited {took:?} on the sleep"
    );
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
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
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
    std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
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
