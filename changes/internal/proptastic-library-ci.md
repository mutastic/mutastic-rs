- **CI runs the proptastic test against the library itself.** A `proptastic` job checks out
  proptastic-rs at a pinned commit and runs `the_library_itself_is_seeded_and_read_the_same` on
  its crate (`just proptastic DIR`), which had only ever skipped. The test now also holds the
  person's seed, colour and shrinking, the stacked report and a refused seed to the library. The
  stand-in in `fixtures/proptastic/surface` names no draws, as the library doesn't: a closure's
  parameter names can't be read at run time, so a counterexample is the value alone, `[0]`.
