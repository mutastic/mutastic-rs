# cargo-mutastic

[mutastic](https://mutastic.io) for Rust, a mutation-testing tool: it makes small changes to your
code, such as `>=` to `>`, and runs your tests against each one. A change no test notices is a
**missed mutant**: a place your tests run but don't check. For each one, mutastic shows the inputs
your tests used, what a test would need to check, and the command that proves the fix.

```sh
cargo binstall cargo-mutastic          # a release's build, with cargo-binstall
cargo install cargo-mutastic --locked  # or built from source
```

That installs `mutastic`, and `cargo-mutastic`, which Cargo runs as `cargo mutastic`. They do the
same thing. In a crate:

```sh
cargo mutastic run
```

- [The Rust edition's docs](https://docs.mutastic.io/rust/): getting started, the operators, the
  commands and the output.
- [The repository](https://github.com/mutastic/mutastic-rs), its
  [README](https://github.com/mutastic/mutastic-rs#readme) and its
  [changelog](https://github.com/mutastic/mutastic-rs/blob/main/CHANGELOG.md).

The crate's library is mutastic's own code, for its tests and for working on mutastic, and its
[API reference](https://docs.rs/cargo-mutastic) keeps nothing from one release to the next.

## Licence

[Apache License 2.0](https://github.com/mutastic/mutastic-rs/blob/main/LICENSE).
