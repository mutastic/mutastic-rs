- **The gate and `mutants` are in the editions' core.** `gate open`, `gate check` and `gate close`,
  with the gate's verdicts, its budget and its count of the tests, and `mutants`, with what each
  set of operators would add to a run and `--estimate`'s pass over the tests' times, move to
  `mutastic-core`'s `command::gate`, `command::mutants` and `test_times`, so an agent's task is
  held, and a set estimated, alike in every edition. Nothing mutastic prints or writes changes.
