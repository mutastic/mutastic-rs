- **The run's model is in the editions' core.** What a run finds (each mutant, its change and
  form, the functions and files), the project, the lines `--at` asks for and the run's result
  (each mutant's, the report, the tests it left out, the flaky and the likely flaky) move to
  `mutastic-core`, with the baseline's verdict on a run. What only an edition knows of them is its
  own, through `edition::Extension`: the Rust edition's is how a test calls a function, the
  package as Cargo has it, and the run's rustc, profile and unsafe mode (`rust_model`). Nothing
  mutastic prints or keeps changes.
