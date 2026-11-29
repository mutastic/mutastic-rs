- **A test that fails beside the others, mutant or not, no longer catches mutants.** A catch's
  tests now run with no mutant in until the catching test fails there, up to 3 times, since the
  test threads order them differently each run and one run can pass by chance. A test that fails
  there in the full suite too, but passes on its own, is no catch: before, its catch stood, for a
  false-catch guard that runs it on its own and so never saw it (decision 39). Scores can fall
  where such catches were false.
