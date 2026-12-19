- **Each crate on crates.io has a page of its own.** `cargo-mutastic`'s page says what mutastic
  does, how to install it and where its docs are, and links https://docs.mutastic.io/rust/ as its
  documentation. `mutastic-core` says, in its description, its page and on docs.rs, that it's
  internal to mutastic and not for direct use. `tastic-cli`, `tastic-output` and `tastic-terminal`
  say in the same places that they're the Tastic tools' shared internals, used by mutastic and
  proptastic, and not for direct use. Each is published only so `cargo install cargo-mutastic`
  builds, and nothing in its API is kept from one release to the next. Each links its API
  reference on docs.rs.
