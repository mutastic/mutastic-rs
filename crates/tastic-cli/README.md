# tastic-cli

**Internal to mutastic, not for direct use.** This crate is part of
[mutastic for Rust](https://github.com/mutastic/mutastic-rs), and is published on crates.io only
so that `cargo install cargo-mutastic` can build. Its API changes with mutastic's releases, with
nothing kept from one release to the next, so a crate that depends on it may break at any of them.

The family's command line: commands, options, environment and exit codes declared once, `--help` and `commands.json` written from them, the one name close to a mistyped word, why a tool couldn't run, and which edition reads a directory, by its build files.

To use mutastic, install [`cargo-mutastic`](https://crates.io/crates/cargo-mutastic), and see
[the Rust edition's docs](https://docs.mutastic.io/rust/). The API reference, for working on
mutastic, is on [docs.rs](https://docs.rs/tastic-cli).

## Licence

[Apache License 2.0](https://github.com/mutastic/mutastic-rs/blob/main/LICENSE).
