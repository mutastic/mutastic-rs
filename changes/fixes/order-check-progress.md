- **Progress names the check for tests that depend on their order.** After the coverage pass, each
  test binary's tests run together, one at a time, with no mutant in. On a slow suite that took
  minutes, while the progress line stood at the pass's last count, as if the run had hung. The line
  now says `running each test binary's tests in order` and counts the binaries, and the coverage
  line's time counts the check.
