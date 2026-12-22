- **A test that fails only for what earlier runs left behind no longer fails the run.** Where
  tests keep a file in the directory they run in, a mutant can leave it as no test run would, and a
  test that caught mutants then failed on its own after them: the run exited 3. Such a test now
  runs once more in a clean copy of that directory, without the files the run's tests made or
  changed. Passing there, it's named `left files` instead of flaky, `run-finished` and
  `mutation.json` list it in `leftFiles`, and the run isn't failed for it, though its catches still
  don't count (decision 79), as in the Java edition.
