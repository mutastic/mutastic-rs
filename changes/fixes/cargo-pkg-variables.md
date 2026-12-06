- **A test sees the `CARGO_PKG_*` variables `cargo test` gives it.** mutastic runs each test binary
  itself, and set only `CARGO_MANIFEST_DIR`, so a test that read `CARGO_PKG_NAME` or
  `CARGO_PKG_VERSION` at run time, as proptastic does to name a property, found it unset. Each test
  binary now has the package's `CARGO_PKG_*` and `CARGO_MANIFEST_PATH`, as cargo sets them.
