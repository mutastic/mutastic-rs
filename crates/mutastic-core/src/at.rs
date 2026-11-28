//! `--at=PATH:LINE[-LINE]`'s lines, as every edition takes them: as typed ([`At`]), and once
//! the edition has found which of the project's files they're in ([`Lines`]).

use std::path::PathBuf;

/// Lines of a source file that `--at` asks for, as typed: `src/lib.rs:17`, or `:17-20` for lines
/// 17 to 20, 1-based and inclusive. Which file the path names is found once the package is read
/// (the edition's `at::files`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    /// The file as typed: absolute, or from where mutastic runs, or from the workspace.
    pub path: String,
    pub from: usize,
    pub to: usize,
}

impl At {
    /// `src/lib.rs:17`, or `src/lib.rs:17-20`: as `--at` takes it, with `file` for the path.
    pub fn typed(&self, file: &str) -> String {
        format!("{file}:{}", self.lines())
    }

    /// `17`, or `17-20`.
    pub fn lines(&self) -> String {
        if self.from == self.to {
            self.from.to_string()
        } else {
            format!("{}-{}", self.from, self.to)
        }
    }
}

/// Lines of one of the package's source files, asked for by `--at`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lines {
    /// The file from the workspace, as a mutant's `file` names it.
    pub file: PathBuf,
    /// The file from the workspace with `/` between its parts, as a card shows it.
    pub shown: String,
    pub at: At,
}

impl Lines {
    /// `src/lib.rs:17-20`: as `--at` takes it, from the workspace.
    pub fn typed(&self) -> String {
        self.at.typed(&self.shown)
    }

    /// `lib.rs`.
    pub fn name(&self) -> String {
        self.file
            .file_name()
            .map_or_else(|| self.shown.clone(), |name| name.to_string_lossy().into())
    }

    /// `line 17 of lib.rs`, `lines 17–20 of lib.rs`.
    pub fn named(&self) -> String {
        let lines = if self.at.from == self.at.to {
            format!("line {}", self.at.from)
        } else {
            format!("lines {}–{}", self.at.from, self.at.to)
        };
        format!("{lines} of {}", self.name())
    }
}

/// `a`, `a and b`, `a, b and c`: as the Java edition lists things.
pub fn listed(items: &[String], word: &str) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} {word} {last}", rest.join(", ")),
    }
}
