- **`just audit`, `just fuzz` and `just sanitize` say how to install what they need.** Without
  cargo-deny, `just audit` stopped with cargo's `no such command: deny`; now it says `brew install
  cargo-deny`, or `cargo install --locked cargo-deny`, and the nightly recipes name the toolchain,
  cargo-fuzz and Miri the same way.
