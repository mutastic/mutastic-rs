- **A task can't hide a test it took away behind tests it added.** `gate check` compared how many
  tests there were, so a task that deleted one test and added three passed. It now looks for each
  test that ran when the task started, and names one that's gone, or a table of cases with fewer
  rows. A test that moved keeps its name and one that was renamed keeps its body, so either still
  counts; one renamed and rewritten at once can't be told from one taken away, so it holds the task.
