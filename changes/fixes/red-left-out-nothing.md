- **A red baseline says when a name left out nothing.** A run stopped because tests fail with no
  mutant in didn't say that a name given to `--exclude-tests` or `exclude-tests:` named no test,
  though that may be why a test meant to be left out still failed. The refusal now has a
  `left out nothing:` line for each, before where the tests' output is.
