//! `mutastic …`: the command run on its own, rather than through Cargo.
fn main() -> std::process::ExitCode {
    mutastic::cli::main(std::env::args_os().collect())
}
