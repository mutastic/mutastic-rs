- **A test whose coverage run started nothing no longer makes its code look untested.** A test
  process that exited before its test library said anything, as a Swift Testing run that writes no
  event stream does, passed with nothing recorded, so the coverage pass took the test to reach no
  code, and the mutants only it reached came out `not covered`. Such a test now runs again, as a
  failing one does, up to three times. One that never starts is left out, and a mutant no other
  test reaches is skipped as `not run: no test started`, as it is when its own tests start none.
