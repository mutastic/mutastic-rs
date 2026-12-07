- **The time left counts each test run's start-up.** It scaled the time so far by the covering
  tests' own time still to run, so where a run's start-up outweighs its tests, as an Xcode
  project's `xcodebuild` does for tests of milliseconds, it began in the days and rose before it
  fell: about 6,750 minutes, then 12,000, for a run of an hour. Each mutant now costs its tests'
  time and a start-up for each test run, measured from the mutants finished so far.
