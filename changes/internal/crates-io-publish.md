- **The release publishes to crates.io.** Once the GitHub release is published, the approved
  publish job publishes `tastic-output`, `tastic-terminal`, `tastic-cli`, `mutastic-core`,
  `cargo-mutastic` (`crates/mutastic`, its library still `mutastic`) and the `mutastic` pointer
  (`pointer/`), skipping any version crates.io has, with `CARGO_REGISTRY_TOKEN` from the `release`
  environment (`.github/secrets.yml`) until trusted publishing. CI's `crates` job packages them on
  every pull request; `release-verify.yml` installs each release with cargo-binstall. The
  operators' pages are copied into the crate, held to `docs/operators/` by
  `tests/operator_pages.rs`. See RELEASING.md's crates.io.
