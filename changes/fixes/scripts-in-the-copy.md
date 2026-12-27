- **A test that runs one of your project's scripts runs it.** mutastic's copy of the project left
  out which files can be run, so a test or build script that ran one failed with `Permission denied`
  there, though it passes under `cargo test`.
