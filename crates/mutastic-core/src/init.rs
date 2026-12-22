//! `mutastic init --agents [DIR]`: notes for a coding agent's always-loaded instructions (decision
//! 76). AGENTS.md is read by most agents, CLAUDE.md by Claude Code, which reads AGENTS.md through a
//! line `@AGENTS.md`. The binary writes the text, so it matches its version: an agent told only
//! that mutastic exists finds `--since` and `next` in the help and doesn't use them.
//!
//! The notes are printed on stdout and nothing else, so `>> AGENTS.md` works; a file is written
//! only with `--write`, in place of a block of notes there, which their first line names the
//! version of.

use std::path::{Path, PathBuf};

/// The notes, `VERSION` the mutastic writing them. Their first line names it, so a later run tells
/// a stale copy; their last ends the block a later `--write` replaces.
pub const NOTES: &str = "\
<!-- mutastic VERSION agent notes: regenerate with `mutastic init --agents` -->
## Mutation testing with mutastic
mutastic makes small changes to the code (mutants) and reports each one no test
notices: a missed mutant, named by an id.
- While changing code: `mutastic run --since=HEAD --format=agent` checks only the
  lines you changed (uncommitted and new files included). After committing, use the
  commit you started from; on a branch, `--since=origin/main` checks the whole branch.
- A full `mutastic run` can take a long time on a large project; use it when asked.
- To close a miss: add or change a test (not production code; never delete,
  disable or loosen a test), then `mutastic verify <id> .` until it passes.
- To understand one: `mutastic explain <id> .`
- To improve existing tests: `mutastic next --format=agent`, close that one,
  then run `next` again until it says nothing is left.
- If a mutant can't be caught: `mutastic ignore <id> --propose --as=equivalent
  --reason=\"Differs only when … That can't happen because …\" .`; a person accepts it.
- CI: `mutastic baseline .` records today's misses; `mutastic run --fail-on-new`
  then fails only on new ones.
- Reference: `mutastic <command> --help`, https://docs.mutastic.io/llms.txt
<!-- end of mutastic agent notes -->
";

/// The file most agents read, in DIR, unless `--write=FILE` names another.
pub const AGENTS: &str = "AGENTS.md";

/// Claude Code's, which reads AGENTS.md only through a line `@AGENTS.md`.
pub const CLAUDE: &str = "CLAUDE.md";

/// How a block of notes starts: a line starting so, and holding [`NAMED`].
const FIRST: &str = "<!-- mutastic ";

/// What a block's first line holds, after the version.
const NAMED: &str = " agent notes";

/// A block's last line, spaces or tabs after it aside.
const LAST: &str = "<!-- end of mutastic agent notes -->";

/// The notes for `version`.
pub fn notes(version: &str) -> String {
    NOTES.replace("VERSION", version)
}

/// A block of notes in a file's text: where it is, its text, and the version its first line names.
#[derive(Debug, PartialEq, Eq)]
pub struct Block<'a> {
    /// Where it starts and ends in the text, its last line's line ending included.
    pub at: std::ops::Range<usize>,
    /// Its text: the file's text at `at`.
    pub text: &'a str,
    /// `1.4.0`: the version that wrote it.
    pub version: &'a str,
}

/// The first block of notes in `text`: from a line starting `<!-- mutastic ` that holds
/// ` agent notes` to the line `<!-- end of mutastic agent notes -->`; none without both.
pub fn block(text: &str) -> Option<Block<'_>> {
    let lines = lines_at(text);
    let (first, start, _) = lines
        .iter()
        .enumerate()
        .find(|(_, (_, line))| line.starts_with(FIRST) && line[FIRST.len()..].contains(NAMED))
        .map(|(index, (start, line))| (index, *start, *line))?;
    let (_, line) = lines[first];
    let version = line[FIRST.len()..]
        .split(char::is_whitespace)
        .next()
        .filter(|version| !version.is_empty())?;
    let end = lines[first..]
        .iter()
        .find(|(_, line)| line.trim_end_matches([' ', '\t', '\r', '\n']) == LAST)
        .map(|(start, line)| start + line.len())?;
    Some(Block {
        at: start..end,
        text: &text[start..end],
        version,
    })
}

/// Each line of `text` with where it starts, its line ending kept.
fn lines_at(text: &str) -> Vec<(usize, &str)> {
    let mut start = 0;
    text.split_inclusive('\n')
        .map(|line| {
            let at = start;
            start += line.len();
            (at, line)
        })
        .collect()
}

/// What `init` was asked: the directory, and `--write` with its file when one is named.
#[derive(Clone, Debug)]
pub struct Asked {
    /// The directory as typed: `.` unless given.
    pub dir: String,
    /// `None` without `--write`; `Some("")` for DIR's AGENTS.md, else the file named.
    pub write: Option<String>,
}

impl Asked {
    /// The file the notes go in: DIR's AGENTS.md, or the one `--write=FILE` names, in DIR.
    pub fn file(&self) -> PathBuf {
        let named = self
            .write
            .as_deref()
            .filter(|named| !named.is_empty())
            .unwrap_or(AGENTS);
        Path::new(&self.dir).join(named)
    }

    /// `mutastic init --agents --write fixtures/pricing`: the command that writes the notes, the
    /// directory quoted for a shell, and left out when it's here.
    pub fn write_command(&self) -> String {
        let here = crate::report::files::is_here(Path::new(&self.dir));
        if here {
            "mutastic init --agents --write".to_string()
        } else {
            format!(
                "mutastic init --agents --write {}",
                crate::command_line::shell(&self.dir)
            )
        }
    }
}

/// What a run without `--write` says on stderr of `file`, whose text is `text`: whether it has
/// these notes, an older version's, or none, and the command that writes them.
pub fn how_to_write(asked: &Asked, text: &str, notes: &str) -> String {
    let shown = shown(&asked.file());
    match block(text) {
        None => format!("To add them to {shown}: {}\n", asked.write_command()),
        Some(block) if block.text == notes => format!("{shown} has these notes already\n"),
        Some(block) => format!(
            "{shown} has mutastic {}'s agent notes. To replace them: {}\n",
            block.version,
            asked.write_command()
        ),
    }
}

/// What `--write` does to a file whose text is `text`: its new text, when it changes, and what to
/// say on stdout.
pub fn written(file: &Path, text: &str, notes: &str, version: &str) -> (Option<String>, String) {
    let shown = shown(file);
    match block(text) {
        Some(block) if block.text == notes => {
            (None, format!("mutastic: {shown} has these notes already"))
        }
        Some(block) => (
            Some(format!(
                "{}{notes}{}",
                &text[..block.at.start],
                &text[block.at.end..]
            )),
            format!(
                "mutastic: replaced {}'s agent notes in {shown} with {version}'s",
                block.version
            ),
        ),
        None => {
            let joined = if text.is_empty() {
                notes.to_string()
            } else if text.ends_with('\n') {
                format!("{text}\n{notes}")
            } else {
                format!("{text}\n\n{notes}")
            };
            (
                Some(joined),
                format!("mutastic: wrote mutastic {version}'s agent notes to {shown}"),
            )
        }
    }
}

/// What to tell a person whose CLAUDE.md, with text `claude`, has neither the notes nor
/// `@AGENTS.md`: Claude Code reads only that file, so notes in AGENTS.md would go unread.
pub fn claude_reads_its_own(claude: &str) -> Option<&'static str> {
    let has_notes = claude
        .lines()
        .any(|line| line.starts_with(FIRST) && line.contains(NAMED));
    let reads_agents = claude.lines().any(|line| line.trim() == "@AGENTS.md");
    (!has_notes && !reads_agents).then_some(
        "Claude Code reads CLAUDE.md: add a line @AGENTS.md to it, or run mutastic init --agents \
         --write=CLAUDE.md",
    )
}

/// The file as mutastic names a path: from where it runs.
fn shown(file: &Path) -> String {
    crate::report::files::from_here(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asked(write: Option<&str>) -> Asked {
        Asked {
            dir: "project".to_string(),
            write: write.map(str::to_string),
        }
    }

    #[test]
    fn the_notes_start_with_their_version_and_end_the_block() {
        let notes = notes("1.5.1");
        assert!(notes.starts_with(
            "<!-- mutastic 1.5.1 agent notes: regenerate with `mutastic init --agents` -->\n\
             ## Mutation testing with mutastic\n"
        ));
        assert!(notes.ends_with(
            "- Reference: `mutastic <command> --help`, https://docs.mutastic.io/llms.txt\n\
             <!-- end of mutastic agent notes -->\n"
        ));
        let found = block(&notes).unwrap();
        assert_eq!((found.text, found.version), (notes.as_str(), "1.5.1"));
    }

    #[test]
    fn a_block_is_found_among_other_text() {
        let text = format!("# Ours\n\n{}\n## After\n", notes("1.4.0"));
        let found = block(&text).unwrap();
        assert_eq!(found.version, "1.4.0");
        assert_eq!(&text[found.at.clone()], notes("1.4.0"));
        assert_eq!(&text[found.at.end..], "\n## After\n");
        // A first line with no end, or an end with no first line, is no block.
        assert_eq!(block("<!-- mutastic 1.4.0 agent notes -->\nno end\n"), None);
        assert_eq!(block("<!-- end of mutastic agent notes -->\n"), None);
        // A first line that names no version is no block's.
        assert_eq!(
            block("<!-- mutastic  agent notes -->\n<!-- end of mutastic agent notes -->\n"),
            None
        );
        // The end may close the file, without a line ending, or with spaces after it.
        let unended =
            "<!-- mutastic 1.4.0 agent notes -->\nx\n<!-- end of mutastic agent notes -->";
        assert_eq!(block(unended).unwrap().at, 0..unended.len());
        let spaced = "<!-- mutastic 2.0 agent notes -->\n<!-- end of mutastic agent notes --> \t\n";
        assert_eq!(block(spaced).unwrap().at, 0..spaced.len());
    }

    #[test]
    fn without_write_it_says_how_to_write_them() {
        let notes = notes("1.5.1");
        assert_eq!(
            how_to_write(&asked(None), "", &notes),
            "To add them to project/AGENTS.md: mutastic init --agents --write project\n"
        );
        assert_eq!(
            how_to_write(&asked(None), &format!("# Ours\n{notes}"), &notes),
            "project/AGENTS.md has these notes already\n"
        );
        assert_eq!(
            how_to_write(&asked(None), &super::notes("1.4.0"), &notes),
            "project/AGENTS.md has mutastic 1.4.0's agent notes. To replace them: mutastic init \
             --agents --write project\n"
        );
        let here = Asked {
            dir: ".".to_string(),
            write: None,
        };
        assert_eq!(here.write_command(), "mutastic init --agents --write");
        let spaced = Asked {
            dir: "my project".to_string(),
            write: None,
        };
        assert_eq!(
            spaced.write_command(),
            "mutastic init --agents --write \"my project\""
        );
    }

    #[test]
    fn write_makes_adds_replaces_or_leaves_them() {
        let notes = notes("1.5.1");
        let file = asked(Some("")).file();
        assert_eq!(file, Path::new("project/AGENTS.md"));
        assert_eq!(
            written(&file, "", &notes, "1.5.1"),
            (
                Some(notes.clone()),
                "mutastic: wrote mutastic 1.5.1's agent notes to project/AGENTS.md".to_string()
            )
        );
        assert_eq!(
            written(&file, "# Our project\nBuild with make.", &notes, "1.5.1").0,
            Some(format!("# Our project\nBuild with make.\n\n{notes}"))
        );
        assert_eq!(
            written(&file, "# Ours\n", &notes, "1.5.1").0,
            Some(format!("# Ours\n\n{notes}"))
        );
        let older = format!("# Ours\n\n{}\n## After\n", super::notes("1.4.0"));
        assert_eq!(
            written(&file, &older, &notes, "1.5.1"),
            (
                Some(format!("# Ours\n\n{notes}\n## After\n")),
                "mutastic: replaced 1.4.0's agent notes in project/AGENTS.md with 1.5.1's"
                    .to_string()
            )
        );
        assert_eq!(
            written(&file, &notes, &notes, "1.5.1"),
            (
                None,
                "mutastic: project/AGENTS.md has these notes already".to_string()
            )
        );
        assert_eq!(
            asked(Some("CLAUDE.md")).file(),
            Path::new("project/CLAUDE.md")
        );
    }

    #[test]
    fn a_claude_md_that_doesnt_read_agents_md_is_said() {
        assert!(claude_reads_its_own("# Claude\nBe brief.\n")
            .is_some_and(|said| said.starts_with("Claude Code reads CLAUDE.md: add a line")));
        assert_eq!(claude_reads_its_own("# Claude\n  @AGENTS.md\n"), None);
        assert_eq!(claude_reads_its_own(&notes("1.4.0")), None);
        // Words like the notes' first line, not at a line's start, aren't the notes.
        assert!(
            claude_reads_its_own("Our agent notes: <!-- mutastic 1.4.0 agent notes -->\n")
                .is_some()
        );
    }
}
