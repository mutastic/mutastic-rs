- **A test that fails after another, without the full suite, no longer catches mutants.** A
  mutant's tests run apart from the rest, so a test that trips on a static or global another left
  set failed there whatever the mutant did, and counted as a catch: an equivalent mutant could read
  as caught. Now a catch counts only if its test passes with no mutant in among the same tests in
  the same order, checked once for each list of tests that catches anything. Where it doesn't, the
  mutant is judged on every test of its binary, and the test is named `! order-dependent: …` and in
  `run-finished`'s `orderDependent` (decision 36). Scores can fall where such catches were false;
  nothing else changes, and `--confirm-catches` is no longer needed for this.
