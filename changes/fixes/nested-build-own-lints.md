- **A test that builds a crate depending on yours, with `cargo` itself, passes under mutastic.**
  Such a build compiles mutastic's copy of your crate outside its wrapper, with your own lints: the
  copy's initialiser, unsafe code, failed `forbid(unsafe_code)`, and its rewrite's parentheses
  failed `deny(warnings)`, so the test failed without any mutant and the run stopped. The
  initialiser is now only in mutastic's own builds, and each function the rewrite touches allows
  the lints it trips. See `docs/concepts/how-a-run-works.md`.
