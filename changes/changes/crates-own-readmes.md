- **Each crate on crates.io has a page of its own.** `cargo-mutastic`'s page says what mutastic
  does, how to install it and where its docs are, and links https://docs.mutastic.io/rust/ as its
  documentation. `mutastic-core`, `tastic-cli`, `tastic-output` and `tastic-terminal` each say,
  in their description, their page and on docs.rs, that they're internal to mutastic and not for
  direct use: they're published only so `cargo install cargo-mutastic` builds, and nothing in
  their API is kept from one release to the next. Each links its API reference on docs.rs.
