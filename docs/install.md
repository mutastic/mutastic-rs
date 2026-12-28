# Installing mutastic

mutastic is one command, `mutastic`, for Rust, Maven and Gradle projects. It's a native program,
with nothing else to install for Rust. In a Maven or Gradle project, it fetches its Java edition the
first time it runs there, and from 1.0.0 the Java edition's newer patches of the same minor version
as they're released: see [One command, two editions](editions.md).

A Maven or Gradle project needs a JDK 25 or later installed for the Java edition. mutastic finds
one itself, so `JAVA_HOME` stays at the JDK your build uses: see [The Java
edition](editions.md#the-java-edition).

## With Cargo

For Rust, mutastic is the `cargo-mutastic` crate, the name Cargo subcommands go by. With
[cargo-binstall](https://github.com/cargo-bins/cargo-binstall), it's a release's build for your
machine, in seconds and with no Rust toolchain to match:

```sh
cargo binstall cargo-mutastic
```

Or Cargo builds it from source:

```sh
cargo install cargo-mutastic --locked
```

Either installs two commands into Cargo's `bin` directory, `mutastic` and `cargo-mutastic`, which
Cargo runs as `cargo mutastic`. They do the same thing. Run the same line again to update.

Building it needs Rust 1.91 or later, the `rust-version` mutastic's parser sets, and a few minutes.
`--locked` builds it with the dependencies its release was built and tested with; without it,
Cargo takes the newest each allows, which may need a newer Rust. Where a release has no build for
your machine, `cargo binstall` builds it the same way.

The `mutastic` crate isn't the tool: it only says to install `cargo-mutastic`. If `cargo install
mutastic` put a `mutastic` in Cargo's `bin` directory, `cargo uninstall mutastic` first.

### In GitHub Actions

[`taiki-e/install-action`](https://github.com/taiki-e/install-action) installs it with
cargo-binstall, from a release's build:

```yaml
- uses: taiki-e/install-action@v2
  with:
    tool: cargo-mutastic
```

`tool: cargo-mutastic@1.5.1` pins a release. Then `cargo mutastic run` or `mutastic run`, as
anywhere else.

## With the installer

Without Cargo, or for a Maven or Gradle project, on macOS or Linux:

```sh
curl -fsSL https://mutastic.io/install.sh | sh
```

On Windows, see [On Windows](#on-windows).

That installs the latest release for this machine: macOS on Apple silicon or Intel, or Linux on
x86-64 or Arm64. The Linux builds are static, so one archive runs on any distribution. It needs
`curl` and `tar`. Run it again to update.

It downloads the release's archive for this machine, checks it against the release's
`SHA256SUMS`, and refuses one that doesn't match. It keeps the release in
`~/.mutastic/native-<version>` and links `mutastic` and `cargo-mutastic` into `~/.local/bin`. If
`~/.local/bin` isn't on your `PATH`, it prints the line to add for your shell. It writes nowhere
else. To uninstall, delete the `~/.mutastic` folder and the two links, `~/.local/bin/mutastic` and
`~/.local/bin/cargo-mutastic`. Leave the rest of `~/.local/bin`: other tools keep their commands
there.

If an earlier installer linked `~/.local/bin/mutastic` to the Java edition, this one replaces that
link. The Java edition's releases stay in `~/.mutastic`, where `mutastic` finds and uses them.

These variables change what it does:

| Variable | Effect |
|---|---|
| `MUTASTIC_NATIVE_VERSION` | The release to install, such as `0.2.1`: the latest unless set |
| `MUTASTIC_HOME` | Where releases are kept: `~/.mutastic` unless set |
| `MUTASTIC_BIN_DIR` | Where the commands are linked: `~/.local/bin` unless set |
| `MUTASTIC_NATIVE_RELEASES` | Where releases are downloaded from, for a mirror: GitHub's releases of `mutastic/mutastic-rs` unless set |

## On Windows

In PowerShell, 5.1 or 7:

```powershell
irm https://mutastic.io/install.ps1 | iex
```

That installs the latest release for Windows on x64 or Arm64. Run it again to update.

It downloads the release's zip for this machine, checks it against the release's `SHA256SUMS`, and
refuses one that doesn't match. It keeps the release in `%USERPROFILE%\.mutastic\native-<version>`,
copies `mutastic.exe` and `cargo-mutastic.exe` into `%USERPROFILE%\.mutastic\bin`, and adds that
folder to your user `Path`, so every terminal you open from then on finds them. The terminal you
ran it in finds them straight away; open a new one for the others.

It reads the same variables as the installer above, and `MUTASTIC_BIN_DIR` is
`%USERPROFILE%\.mutastic\bin` unless set. `MUTASTIC_NATIVE_RELEASES` may be a folder laid out as a
release is, with `MUTASTIC_NATIVE_VERSION` set. In a Maven or Gradle project, mutastic keeps its
Java edition in `%USERPROFILE%\.mutastic` too.

To uninstall, delete `%USERPROFILE%\.mutastic`, and take `%USERPROFILE%\.mutastic\bin` out of your
user `Path`: in Start, search for "environment variables", choose "Edit environment variables for
your account", then edit `Path`.

In Git Bash, MSYS2 or Cygwin, `curl -fsSL https://mutastic.io/install.sh | sh` installs the same
Windows release into the same folders, but puts `%USERPROFILE%\.mutastic\bin` on that shell's
`PATH` only: it prints the line to add. The PowerShell line puts it on every terminal's.

### With Scoop

Each release has a [Scoop](https://scoop.sh) manifest, `mutastic.json`, which Scoop installs
from directly:

```powershell
scoop install `
  https://github.com/mutastic/mutastic-rs/releases/latest/download/mutastic.json
```

## Check it

`mutastic --version` says which version you have, and each edition's. Before the Java edition is
fetched:

<!-- output: reference/version -->
```text
mutastic 1.6.0
Rust edition 1.6.0, built in
Java edition: not fetched yet, which happens the first time mutastic runs in a Maven or Gradle project
Swift edition: not installed
```

Next: [Getting started](getting-started.md) runs mutastic on a small crate, and closes the gap it
finds.

## From source

To work on mutastic itself, build it from a clone with a Rust toolchain. Stable is fine:

```sh
git clone https://github.com/mutastic/mutastic-rs.git
cd mutastic-rs
cargo install --path crates/mutastic
```

That installs the same two commands into Cargo's `bin` directory. From a clone, `sh
scripts/install.sh` runs the installer itself.

## How a release is laid out

Each release, tagged `v<version>`, holds an archive for each system, named for its os and
architecture, `SHA256SUMS`, and Scoop's manifest:

```text
mutastic-<version>-macos-arm64.tar.gz
mutastic-<version>-macos-x86_64.tar.gz
mutastic-<version>-linux-x86_64.tar.gz
mutastic-<version>-linux-arm64.tar.gz
mutastic-<version>-windows-x86_64.zip
mutastic-<version>-windows-arm64.zip
SHA256SUMS
mutastic.json
```

Each archive holds one directory, `mutastic-<version>-<os>-<arch>/`, with `mutastic` and
`cargo-mutastic` (`.exe` on Windows), the licence and the README. The Windows builds need nothing
else installed. The release workflow builds them from the tag, and installs the Windows builds with
both installers on Windows before the release is drafted. Every release is on crates.io too, as
`cargo-mutastic`, whose `[package.metadata.binstall]` names these archives.
