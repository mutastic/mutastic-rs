- **Tests that write a file in the package's directory run their mutants one at a time.** cargo
  runs a package's tests in its directory, which every worker shares, so tests that keep a file
  there by a relative path, as an embedded database keeps its log, wrote it under each other, and
  a test that failed for that counted as a catch. The directory is listed before the coverage pass
  and after it, leaving out mutastic's own directory, version control's and `target`; when the
  tests made, changed or deleted a file there, every mutant runs on one worker, and the run says
  `note      tests write execution_log.db in the working directory, so mutants ran one at a time`
  (decision 37). Such runs take longer, and their scores can fall to what the tests really catch.
