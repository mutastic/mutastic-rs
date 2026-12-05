# mutastic is `cargo-mutastic`

[mutastic](https://mutastic.io), mutation testing for Rust, is published as
[`cargo-mutastic`](https://crates.io/crates/cargo-mutastic), the name Cargo subcommands go by. It
installs two commands that do the same thing, `mutastic` and `cargo mutastic`.

```sh
cargo binstall cargo-mutastic          # a release's build, with cargo-binstall
cargo install cargo-mutastic --locked  # or built from source
```

In GitHub Actions:

```yaml
- uses: taiki-e/install-action@v2
  with:
    tool: cargo-mutastic
```

This crate, `mutastic`, only points there. Its `mutastic` command prints the lines above and exits
with status 2. If you installed it, `cargo uninstall mutastic` first.

Without Cargo, or for Maven and Gradle projects, see
[Installing mutastic](https://github.com/mutastic/mutastic-rs/blob/main/docs/install.md).
