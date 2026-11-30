- **A run whose tests reached none of its mutants says so.** When the tests ran but reached none of
  the mutants a run scored, every one not covered, the run says the score says nothing of the
  tests, and that if the tests do run the code, mutastic's coverage didn't record it: a warning in
  the summary, the same line among the agent format's head lines, and `noTestReached: true` on
  `run-finished`. A whole run whose coverage recorded nothing is still refused; a shard, `--since`,
  `--only` or a run with tests left out passed such a run in silence.
