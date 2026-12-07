- **A run hints at what to run next, with real values, only where it applies.** The fixed `Next:`
  line of commands to fill in is gone. Instead, a `hint:` line offers `mutastic explain <id> <dir>`
  after a run with one miss, `mutastic next <dir>` with two or more, and after a run of every
  mutant that took two minutes or more, `mutastic run --since=<ref> <dir>` with how many of the
  run's mutants your branch's or your uncommitted changes hold; a progress note names it before a
  long run too. `next` carries the run's `--since` and `--operators` as typed, and that `run` its
  `--operators`, so they're of the mutants it made. The agent format ends with the same `hint:` lines, and
  `run-finished` has them as `hints`. `MUTASTIC_HINTS=0` turns them off (mutastic decision 74).
