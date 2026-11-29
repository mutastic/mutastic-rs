- **The HTML report's Tests view says its catches are first catches.** A test's caught count is
  of the mutants it caught first, so with the mutants other tests caught first it came to far less
  than it reached, and the columns didn't seem to add up. The column is now **Caught first**, a
  note under the list says what Reached and caught mean, and a run with `--kill-matrix`, which
  records every test that failed on a mutant, adds an **Also caught** column for the rest.
