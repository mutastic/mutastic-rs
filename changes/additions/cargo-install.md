- **mutastic installs with Cargo: `cargo binstall cargo-mutastic` or `cargo install
  cargo-mutastic --locked`.** Each release is on crates.io as `cargo-mutastic`, the name Cargo
  subcommands go by, and installs `mutastic` and `cargo mutastic`. `cargo binstall` takes the
  release's build for your machine, as `taiki-e/install-action` does in GitHub Actions with `tool:
  cargo-mutastic`; `cargo install` builds it, on Rust 1.91 or later. The `mutastic` crate only
  points there: its `mutastic` prints how to install `cargo-mutastic` and exits 2. The installers
  stay, for everyone else. See `docs/install.md`.
