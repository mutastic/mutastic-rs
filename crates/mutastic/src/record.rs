//! What a run found, kept for the next run to compare with, as `mutastic-core`'s
//! [`record`](mutastic_core::record) keeps it for every edition: here, a Rust package's run, and
//! the hash of the mutastic that ran it.

pub use mutastic_core::record::*;

use sha2::{Digest, Sha256};

/// The hash of the mutastic that's running, so a rebuilt mutastic counts as a different one even
/// at the same version; its version, where its file can't be read.
pub fn tool() -> String {
    let bytes = std::env::current_exe().and_then(std::fs::read);
    match bytes {
        Ok(bytes) => Sha256::digest(&bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
        Err(_) => env!("CARGO_PKG_VERSION").to_string(),
    }
}
