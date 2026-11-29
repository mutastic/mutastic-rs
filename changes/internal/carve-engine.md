- **The run itself is in the editions' core.** Choosing the mutants a run asks for, the one build,
  the coverage pass and its flaky tests, each mutant against the tests that reach it on
  `--workers` threads under the time limits, `--confirm-catches` and `--kill-matrix`, the
  false-catch guard and the likely-flaky tests move to `mutastic-core`'s `engine`, `limits`,
  `guard` and `likely`, so every edition judges a catch alike. An edition gives what only it knows
  through `engine::Running`: its finder, build and test runner, how its tests run one at a time,
  what a crash, an exit and a catch mean in its language, its compiler, and the tests it suggests.
  Nothing mutastic prints or writes changes.
