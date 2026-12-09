# One command, two editions

`mutastic` is one command for Rust, Maven and Gradle projects. The Rust edition is the command
itself. The Java edition runs Maven and Gradle projects: the first time `mutastic` runs in one, it
fetches the Java edition and hands it the command. Nothing about the Java edition is downloaded
until then, so a Rust-only machine never has it.

## Which edition runs

The directory a command points at decides, by its build file: the directory given, `.` when none
is, or the nearest directory above it with a build file.

| Build file | Edition |
|---|---|
| `Cargo.toml` | Rust |
| `pom.xml` | Java |
| `build.gradle.kts` | Java |
| `build.gradle` | Java |
| `settings.gradle.kts` | Java |
| `settings.gradle` | Java |
| `Package.swift` | Swift |
| an `.xcworkspace` or `.xcodeproj` directory | Swift |

With no build file in the directory or above it, the Rust edition answers, and says there's no
project there. `--edition=rust`, `--edition=java` or `--edition=swift` decides instead, for any
command:

```sh
mutastic run --edition=java
```

A directory with the build files of two editions, `Cargo.toml` beside `pom.xml` or beside
`Package.swift`, could be either edition's, so mutastic doesn't guess: it stops, and asks for
`--edition`.

## A Rust crate inside a Gradle build

A tree can hold both: a Gradle build with a Rust crate inside it, say, for a native library at
`native/src/main/rust`. Each is a project of its own, run by its own edition, so point mutastic at
the one you mean:

```sh
mutastic run                       # the Gradle build, with the Java edition
mutastic run native/src/main/rust  # the crate, with the Rust edition
```

At the Gradle build's root, `mutastic run` runs the Java edition, and first says which Rust crates
the build holds, with the command for each. The Java edition doesn't mutate Rust code, and the Rust
edition doesn't mutate Java, Kotlin or Gradle code.

The same goes for a coding agent's gate, which runs at the project's root: in a Gradle build, it
checks the mutants on the Java and Kotlin lines a task changes, not the crate's. To gate the
crate's changes, start the agent in the crate's directory.

## Everything goes through

The Java edition gets the command exactly as it was typed, without `--edition`, and its output and
exit status are the command's. Every command and option the Java edition has works through
`mutastic`, including those the Rust edition doesn't have, so a coding agent's plugin that runs
`mutastic gate check` works in either kind of project.

## The Java edition

The Java edition runs on JDK 25 or later. Your build needn't: an older Gradle can't run on JDK 25,
and an older Mockito can't mock there. So mutastic finds a JDK for the Java edition alone, and your
build and its tests run on the `JAVA_HOME` and `PATH` you gave them.

mutastic takes `MUTASTIC_JAVA_HOME` when it's set. Otherwise it takes the newest JDK 25 or later of
`JAVA_HOME` and those installed where SDKMAN, asdf, mise, Gradle (`~/.gradle/jdks`), IntelliJ
(`~/.jdks`), Homebrew, macOS (`/usr/libexec/java_home`) and Linux (`/usr/lib/jvm`) keep JDKs; on
Windows, where Gradle, IntelliJ, Scoop and the JDKs' installers keep them. A JDK reads class files
only as new as itself, so the newest reads the most: code compiled for JDK 26 needs the Java edition
on 26 or later. The `java` on the `PATH` is asked last. mutastic finds a JDK before it downloads
anything, and when there's none it says where it looked:

```sh
export MUTASTIC_JAVA_HOME=/path/to/jdk-25
```

| What | Runs on |
|---|---|
| Your build: Gradle or Maven | `JAVA_HOME`, or the `java` on the `PATH`, as you gave them |
| Your tests | The JDK your build's test task uses: its toolchain, else the build's own JDK |
| The Java edition | `MUTASTIC_JAVA_HOME`, else the newest JDK 25 or later found |

It keeps each release of the Java edition in `~/.mutastic/mutastic-<version>`, as the Java
edition's own installer does, so a release installed that way is used as it is. A download is
checked against its release's `SHA256SUMS` before it's kept, and one that doesn't match, or a
release with no `SHA256SUMS`, is refused. A release fetched is run once with `--version` before
it's used: one that can't start stops with [`java-edition`](reference/errors.md#java-edition) and
exit 2, saying what it said, and isn't kept.

Without a version asked for, mutastic uses the newest Java edition of its own major and minor
version. From 1.0.0 the two editions release each minor version together, and either may ship a
patch alone, so `mutastic 1.2.0` runs the newest Java edition 1.2.x: 1.2.3 once that's released,
fetching it if it isn't kept. It looks up the Java edition's releases (their feed,
`releases.atom`) at most once a day, writing down what it found in `~/.mutastic/.java-releases`,
and looks sooner only when none it knows of matches. When the releases can't be reached, or the newest
can't be fetched yet, it uses the newest matching release it has kept. Before 1.0.0 the editions' versions don't match, so it
uses the newest release it has kept, and fetches the latest when it has none.

| Variable | Effect |
|---|---|
| `MUTASTIC_VERSION` | The Java edition's release to use, exactly, such as `1.2.0`, fetched if it isn't kept. Nothing is looked up |
| `MUTASTIC_HOME` | Where releases are kept: `~/.mutastic` unless set |
| `MUTASTIC_JAVA_ENGINE` | A Java edition's `bin/mutastic` to run instead, such as one built from its source. Nothing is fetched |
| `MUTASTIC_JAVA_HOME` | The JDK the Java edition runs on, 25 or later, taken as it is. Unset, the newest JDK 25 or later found |
| `MUTASTIC_JAVA_RELEASES` | Where releases are downloaded from, for a mirror: GitHub's releases of `mutastic/mutastic` unless set. A mirror serves `releases.atom` beside them, or at least `latest` |
| `MUTASTIC_COLUMNS` | The terminal's width, which the JDK can't ask for: `mutastic` sets it for the Java edition on a terminal, unless it's set already |
| `MUTASTIC_STDERR_TTY` | Whether stderr is a terminal, `1` or `0`, which the JDK can't tell: `mutastic` sets it for the Java edition, unless it's set already |

From 1.0.0, a Java edition patch reaches you within a day of its release, and a new minor version
comes with the `mutastic` of that minor version. To use another, or before 1.0.0, set
`MUTASTIC_VERSION` to it. Removing a release's directory from `~/.mutastic` removes it.

## The Swift edition

The Swift edition, for SwiftPM packages and Xcode projects on macOS and Linux, is released with
the others from 1.5.0. `mutastic` in a Swift package or an Xcode project runs it: the newest
installed in `~/.mutastic/swift-<version>/` of this `mutastic`'s minor version, or else the newest.
With none installed, it's fetched the first time, as the Java edition is: the release for this
machine, `mutastic-swift-<version>-<os>-<arch>.tar.gz`, from GitHub's releases of
`mutastic/mutastic-swift` (`MUTASTIC_SWIFT_RELEASES` for a mirror, serving `releases.atom` beside
them), checked against its `SHA256SUMS` and kept in `~/.mutastic/swift-<version>/`, with its site
finder beside it. It's handed the command exactly as it was typed, without `--edition`, as the Java
edition is, and its output and exit status are the command's. It's run once with `--version` first:
one that can't start, built for a newer glibc than this machine's say, stops with
[`swift-edition`](reference/errors.md#swift-edition) and exit 2, with what the system said, not with
the 1 a score below the threshold ends with.

With none installed and no release found to fetch, offline say, `mutastic` stops with
[`swift-edition`](reference/errors.md#swift-edition), and says so, rather than look for a Cargo
project that isn't there:

<!-- output: errors/swift-edition -->
```text
mutastic: shop is a Swift package, but no Swift edition is installed, and mutastic couldn't find a release of it to fetch: check the connection, or set MUTASTIC_SWIFT_RELEASES to a mirror. To run a Swift edition built from its source, name its mutastic in MUTASTIC_SWIFT_ENGINE:
  MUTASTIC_SWIFT_ENGINE=<path to its mutastic> mutastic run
```

A Swift edition built from its source, installed with `just install` in its checkout, goes in
`~/.mutastic/swift-<version>/` too, and runs as a release does. To run another, name its
`mutastic-swift` in `MUTASTIC_SWIFT_ENGINE`:

```sh
MUTASTIC_SWIFT_ENGINE=~/Code/mutastic-swift/target/release/mutastic-swift \
  mutastic run
```

## Which versions

`mutastic --version` says the command's version, and each edition's. Before the Java edition is
fetched:

<!-- output: reference/version -->
```text
mutastic 1.5.2
Rust edition 1.5.2, built in
Java edition: not fetched yet, which happens the first time mutastic runs in a Maven or Gradle project
Swift edition: not installed
```

Once the Java edition is fetched, its line names its version and where it's kept, and so does the
Swift edition's once it's installed in `~/.mutastic/swift-<version>/`.
