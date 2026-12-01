- **Release archives are named for people.** `mutastic-1.5.0-macos-arm64.tar.gz`, `-linux-x86_64`,
  `-windows-arm64.zip` and so on, by os and architecture, where they were named by Rust's target
  (`mutastic-1.4.0-x86_64-unknown-linux-musl.tar.gz`). The installers, Scoop's manifest,
  cargo-binstall and the Swift edition's first-use fetch take the new names; the installers still
  find a release from before 1.5.0 by its old ones, and 1.5.0 is attached under both.
