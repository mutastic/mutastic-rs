- **The gate, the progress, a split run's shares and `verify`'s words are in the editions' core.**
  `mutastic gate`'s task, its budget and its count of the tests in the background, the progress
  line and its live events, `--shard` and `--from-shards`, and what `verify` says of each mutant
  move to `mutastic-core`, so every edition holds an agent's task and shows a run the same way.
  What only an edition knows it gives through traits: Cargo's and rustc's words and the terminal
  (`progress::Progressing`), Rust's test attributes (`gate::TestCode`), and reading the package
  and listing its tests for the count (`gate_count::Counting`). Nothing mutastic prints or writes
  changes.
