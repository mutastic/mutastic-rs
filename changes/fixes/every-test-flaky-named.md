- **A run whose every test was left out as flaky says so, and names them.** A test that fails in
  the coverage pass and passes when run again on its own is left out as likely flaky. When that
  was every test, the run went on with none and said "Found no tests … write a #[test]". It now
  stops as a red baseline, exit 3, as the Java edition does, naming each test and what it failed
  with.
