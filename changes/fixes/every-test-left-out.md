- **A run whose names leave out every test stops, saying so.** `--exclude-tests` or
  `mutastic.yaml`'s `exclude-tests:` that left out every test ran on with none: every mutant not
  covered, a score of 0%, and "Found no tests … write a #[test] that calls this code", blaming the
  project for what the run's own names did. It now stops with `no-tests`, as the Java edition does:
  `no test ran in pricing: every test it runs was left out by --exclude-tests or mutastic.yaml's
  exclude-tests:, so there's nothing to judge a mutant by. Leave out fewer than all of them. Left
  out: tests, pricing`.
