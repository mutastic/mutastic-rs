- **A slow test is no longer called flaky.** The coverage pass stops a test at 5 minutes and runs it
  again. One that takes nearly that long could be stopped, then pass, and was reported as `failed,
  then passed`, so you'd look for something random in it. It's now named `too slow`, with the limit
  and how long it took when it passed, and what brings it back: make it faster or split it. The
  events say it too, as `stopped` in its `flakyEvidence`.
