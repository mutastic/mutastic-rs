- **A catch by a test that depends on its order counts only if the test fails alone with the
  mutant too.** libtest runs a binary's tests side by side, so a test that fails after another
  leaves a global set could fail in a mutant's run whatever the mutant did, and the run of the
  same tests without it pass: a catch no test made. Once the coverage pass is done, each binary's
  tests now run once together, one at a time with no mutant in, and when some fail there the run
  says so after the coverage line: `note      tests depend on order: 1 fails when run one at a
  time in declaration order (…), so a catch by one of them counts only if it fails alone with the
  mutant too`. A mutant's failure by one of those tests that passes alone with the mutant in is
  dropped; the test isn't named flaky, and its other catches stand (decision 40). Scores can fall
  where such catches were false; a run costs one more run of each binary's tests, one at a time.
