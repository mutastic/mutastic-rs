//! Messages kept in `outbox.txt`, by a path relative to the directory the tests run in, until
//! they're sent, as an embedded database keeps its journal. Nothing clears it: a message a run
//! leaves there is still there for the next run.

use std::io::Write;

const FILE: &str = "outbox.txt";

/// Sends `message`: kept in the outbox while it's on its way, and taken out once it's gone.
pub fn send(message: &str) -> std::io::Result<String> {
    let mut outbox = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(FILE)?;
    writeln!(outbox, "{message}")?;
    let sent = format!("sent {message}");
    forget(message)?;
    Ok(sent)
}

/// The messages not sent yet.
pub fn unsent() -> std::io::Result<Vec<String>> {
    if !std::path::Path::new(FILE).exists() {
        return Ok(Vec::new());
    }
    Ok(std::fs::read_to_string(FILE)?
        .lines()
        .map(str::to_string)
        .collect())
}

fn forget(message: &str) -> std::io::Result<()> {
    let mut left = unsent()?;
    if let Some(at) = left.iter().position(|kept| kept == message) {
        left.remove(at);
    }
    let text: String = left.iter().map(|kept| format!("{kept}\n")).collect();
    std::fs::write(FILE, text)
}
