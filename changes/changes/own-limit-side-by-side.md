- **A test that hangs beside others is stopped at its own limit.** A mutant's tests run side by
  side, and one that hung waited out the whole group's limit: on base64, a mutant whose one hung
  test ran beside 105 others took 250 s to time out. libtest starts a binary's tests in name order,
  the next as each finishes, so its results say which are running, and the run now stops once one
  of them passes five times its own time and a second, never before ten seconds. That mutant takes
  10 s, and is timed out as before. See
  [How long a mutant's tests may run](docs/troubleshooting.md#how-long-a-mutants-tests-may-run).
