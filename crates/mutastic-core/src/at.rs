//! `--at=PATH:LINE[-LINE]`'s lines, as every edition takes them: as typed ([`At`]), and once
//! the edition has found which of the project's files they're in ([`Lines`]).

use std::path::PathBuf;

/// The most a line's number can be: no source file is longer.
const MOST: usize = 10_000_000;

/// Lines of a source file that `--at` asks for, as typed: `src/lib.rs:17`, or `:17-20` for lines
/// 17 to 20, 1-based and inclusive. Which file the path names is found once the package is read
/// (the edition's `at::files`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct At {
    /// The file as typed: absolute, or from where mutastic runs, or from the workspace.
    pub path: String,
    /// The first line asked for, 1-based.
    pub from: usize,
    /// The last line asked for, 1-based and inclusive: `from` again for a single line.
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
    /// The lines as typed.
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

/// Each of `--at=PATH:LINE[-LINE][,…]`'s files and lines, each error ending in `takes`, what
/// `--at` takes in the edition's words. The lines are read from the right, so a
/// Windows path's drive, `C:\work\src\lib.rs:17`, stays in the path.
pub fn parse(given: &str, takes: &str) -> Result<Vec<At>, String> {
    if given.trim().is_empty() {
        return Err(format!("--at needs a value. {takes}"));
    }
    given
        .split(',')
        .map(|each| {
            if each.trim().is_empty() {
                Err(format!(
                    "--at={given} has an empty one between its commas. {takes}"
                ))
            } else {
                one(each.trim(), takes)
            }
        })
        .collect()
}

/// One file and its lines.
fn one(typed: &str, takes: &str) -> Result<At, String> {
    let no_line = || format!("--at={typed} has no line. {takes}");
    let (path, lines) = typed.rsplit_once(':').ok_or_else(no_line)?;
    let (from, to) = match lines.split_once('-') {
        Some((from, to)) => (from, Some(to)),
        None => (lines, None),
    };
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if path.is_empty() || !digits(from) || !to.is_none_or(digits) {
        return Err(no_line());
    }
    // `mutants` prints a place to the column, `src/lib.rs:17:15`: the line is the one before it.
    if let Some((file, line)) = path.rsplit_once(':') {
        if !file.is_empty() && digits(line) {
            return Err(format!(
                "--at takes a line, not a column: --at={file}:{line}"
            ));
        }
    }
    let from = line(typed, from)?;
    let last = match to {
        Some(to) => line(typed, to)?,
        None => from,
    };
    if last < from {
        return Err(format!(
            "--at={typed} ends before it starts: --at={path}:{last}-{from}"
        ));
    }
    Ok(At {
        path: path.to_string(),
        from,
        to: last,
    })
}

/// A line's number, from 1.
fn line(typed: &str, number: &str) -> Result<usize, String> {
    let line = if number.len() > MOST.to_string().len() {
        0
    } else {
        number.parse().unwrap_or(0)
    };
    if (1..=MOST).contains(&line) {
        Ok(line)
    } else {
        Err(format!(
            "--at={typed}: a file's lines are numbered from 1, as an editor shows them"
        ))
    }
}
