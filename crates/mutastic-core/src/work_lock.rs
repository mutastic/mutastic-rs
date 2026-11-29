//! One run at a time in a project's work directory, as the Java edition's `WorkLock` holds it. Two
//! runs on one project at once (an agent's gate and a person's run) write each other's build,
//! coverage and records in the middle of a run, so a mutant could be judged by the other run's
//! reach: a false catch, or a share's record left all not covered. The first run holds `lock` in
//! the directory until its process ends; a second waits for it, and says so once.
//!
//! A run in this process that's already holding the directory doesn't wait on itself: a gate runs
//! more than one run in the same process, one after another. So the lock is the process's, held
//! from its first run until it ends, reports and records included, and let go by the system when
//! it ends, however it ends: a Ctrl-C while waiting or running leaves the `lock` file, as the
//! Java edition's does, but nothing holding it.

use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::failure::Failure;

/// Its name in the work directory.
pub const FILE: &str = "lock";

/// The work directories this process holds, each with the open `lock` that holds it.
static HELD: Mutex<Vec<(PathBuf, File)>> = Mutex::new(Vec::new());

/// Holds `directory`, the work directory of a `project` (`package`), for the rest of this
/// process: at once when no other process holds it, else once it's let go, saying on stderr that
/// it's waiting. A file system that can't lock files holds nothing, and the run goes on.
pub fn hold(directory: &Path, project: &str) -> Result<(), Failure> {
    let mut held = HELD.lock().unwrap_or_else(PoisonError::into_inner);
    if held.iter().any(|(holding, _)| holding == directory) {
        return Ok(());
    }
    std::fs::create_dir_all(directory).map_err(|error| {
        crate::failure::disk(format!("couldn't make {}: {error}", directory.display()))
    })?;
    let file = directory.join(FILE);
    let lock = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&file)
        .map_err(|error| {
            crate::failure::disk(format!("couldn't open {}: {error}", file.display()))
        })?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(TryLockError::WouldBlock) => {
            let said = waiting(project, &file);
            let _ = std::io::Write::write_all(&mut std::io::stderr(), said.as_bytes());
            if let Err(error) = lock.lock() {
                return Err(crate::failure::disk(format!(
                    "couldn't lock {}: {error}",
                    file.display()
                )));
            }
        }
        Err(TryLockError::Error(error)) if error.kind() == std::io::ErrorKind::Unsupported => {
            return Ok(());
        }
        Err(TryLockError::Error(error)) => {
            return Err(crate::failure::disk(format!(
                "couldn't lock {}: {error}",
                file.display()
            )));
        }
    }
    held.push((directory.to_path_buf(), lock));
    Ok(())
}

/// What a run waiting for the lock says, once: as the Java edition says it, in the edition's word
/// for the project.
pub fn waiting(project: &str, file: &Path) -> String {
    format!(
        "mutastic: waiting for another mutastic run on this {project} to finish ({})\n",
        file.display()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A held directory is held again by the same process without waiting, and its `lock` file
    /// is there; another open of that file can't take it while it's held.
    #[test]
    fn a_process_holds_its_work_directory_once_and_others_cant_take_it() {
        let dir = std::env::temp_dir().join(format!("mutastic-work-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        hold(&dir, "package").unwrap();
        hold(&dir, "package").unwrap();
        let other = File::options().write(true).open(dir.join(FILE)).unwrap();
        assert!(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
    }

    #[test]
    fn the_wait_is_said_as_the_java_edition_says_it() {
        assert_eq!(
            waiting("package", Path::new("/w/target/mutastic/lock")),
            "mutastic: waiting for another mutastic run on this package to finish (/w/target/mutastic/lock)\n"
        );
    }
}
