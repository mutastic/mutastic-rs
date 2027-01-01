- **Mutants with quick tests take about a quarter less time.** mutastic looked for the end of a test
  run less and less often, up to twice as long after it as the run took. It now looks again within a
  sixteenth of the time the run has taken. A project of 440 mutants with tests of a few milliseconds
  went from 2.1 to 1.7 seconds.
