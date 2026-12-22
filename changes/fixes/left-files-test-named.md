- **A mutant reached only by a test that failed for left files says so.** Such a test's catches don't
  count, so the mutant comes back not covered, and the run said no test reaches its line. It now
  says `covered only by a test that fails without the mutant` and names the test, in the card and in
  `coveredOnlyBy`, as for a test that fails on its own (decision 80), as in the Java edition.
