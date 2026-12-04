- **The `NotReached` status is read and counted.** The Java edition now calls a mutant whose
  covering tests all passed without running it `NotReached` (decision 71), out of the score. This
  edition doesn't detect it yet, but reads it back, counts it in the summary and `run-finished`'s
  `notReached`, leaves it out of the score, and writes it to `mutation.json` as `Ignored`.
