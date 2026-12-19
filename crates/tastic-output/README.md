# tastic-output

**The Tastic tools' shared internals, not for direct use.** This crate is shared by
[mutastic](https://github.com/mutastic/mutastic-rs) and
[proptastic](https://github.com/proptastic/proptastic-rs), the Tastic tools for Rust, and lives in
mutastic's repository. It's published on crates.io only so that `cargo install cargo-mutastic` can
build. Its API may change in any release of either tool, with nothing kept from one release to the
next, so a crate that depends on it may break at any of them.

The output kit the family's tools print with: colour roles, glyphs and labels, text from a project escaped and fenced for an agent, help's layout, a live progress line, and an event stream's envelope.

To use mutastic, install [`cargo-mutastic`](https://crates.io/crates/cargo-mutastic), and see
[the Rust edition's docs](https://docs.mutastic.io/rust/). To use proptastic, see
[proptastic for Rust](https://github.com/proptastic/proptastic-rs). The API reference, for working
on the tools, is on [docs.rs](https://docs.rs/tastic-output).

## Licence

[Apache License 2.0](https://github.com/mutastic/mutastic-rs/blob/main/LICENSE).
