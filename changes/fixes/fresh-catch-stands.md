- **A fresh catch is no longer dropped because the last run didn't cover the mutant.** A test was
  named likely flaky when a mutant it caught changed result since the last run, and a mutant not
  covered then counted as a change, though no test ran on it there. After two runs at once on one
  package left a record with every mutant not covered, the next run's catches all read as flaky,
  and its mutants as not covered. A change now counts only between two runs that both ran the
  mutant's tests (decision 27).
