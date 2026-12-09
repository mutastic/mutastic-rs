- **A catch is described by the test that caught it.** When two tests caught a mutant, failing
  differently, a `mutant-finished` event named the first with `caughtBy`, `caughtInput` and
  `failureOrigin`, but gave the other's panic as `caughtWith`: an assertion's catch could read as
  `panic: attempt to subtract with overflow`, and `verify` said it was caught through that panic.
  `caughtWith` was the first language panic anywhere in the run's output; it's now read from the
  catching test's own output, as the other fields are.
