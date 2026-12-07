- **A run under `cargo llvm-cov show-env` leaves no coverage profiles behind.** mutastic passed the
  environment on, so its copy was built through cargo-llvm-cov's wrapper with
  `-C instrument-coverage`, and every test process it started wrote a profile to
  `LLVM_PROFILE_FILE`: 645 of them, 12 MB, in the user's `target/` on one crate. mutastic records
  what tests reach on its own, so its builds and test runs now leave the instrumentation out; the
  coverage report is the same as before.
