- **A mutant only failing tests reached gets a card that says so.** When every test that reached
  a mutant fails on its own, with no mutant in, the run leaves those tests out and the mutant ends
  up not covered, with nothing said but `rendered: null`. It stays not covered, with its own reason,
  `covered only by a test that fails without the mutant`, in `statusReason` and `mutation.json`;
  the event names the tests as `coveredOnlyBy`; and it has a card in the human and agent formats,
  `explain` and the event's `rendered`: the test fails even without the mutant, so nothing could
  catch the change; make it pass on its own, or leave it out under `exclude-tests:` with its reason
  (an agent proposes it), then run the mutant again (mutastic decision 80).
