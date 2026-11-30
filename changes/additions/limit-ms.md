- **A timed-out mutant's `mutant-finished` has `limitMs`:** the time limit its tests were stopped
  at, in milliseconds (the group's, a test's own when they ran one at a time, or what was left
  under the ceiling). Beside `durationMs`, it tells a mutant stopped at its limit from one whose
  run went on far past it.
