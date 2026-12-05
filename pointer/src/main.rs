//! `cargo install mutastic` installs this, which only says where mutastic is: the
//! `cargo-mutastic` crate, which installs `mutastic` and `cargo mutastic`.

use std::process::ExitCode;

const MOVED: &str = "\
mutastic is the cargo-mutastic crate, which installs `mutastic` and `cargo mutastic`.
This `mutastic` came from the mutastic crate, which only points there. Replace it:

    cargo uninstall mutastic
    cargo binstall cargo-mutastic          # a release's build, with cargo-binstall
    cargo install cargo-mutastic --locked  # or built here

Or without Cargo: https://mutastic.io/install.sh, and docs.mutastic.io for the rest.
";

fn main() -> ExitCode {
    eprint!("{MOVED}");
    // 2, as mutastic exits when it can't run at all: a script that ran this must not pass.
    ExitCode::from(2)
}
