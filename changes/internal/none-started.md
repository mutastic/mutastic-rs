- **A test run says how many tests started.** The core's `Outcome` has `started`, the tests the
  test library said it started, and `none_started` says when a run started none of those that
  started with no mutant in: such a mutant is left out of the score, `not run: no test started`,
  rather than read as missed. Rust's runner counts libtest's `running N tests` line, so nothing
  mutastic prints changes. `Crate` is `Default` for any edition's extension, not only one whose
  types are.
