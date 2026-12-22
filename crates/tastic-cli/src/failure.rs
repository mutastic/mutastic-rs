//! Why a tool couldn't run, in the family's shape: a code that names the kind of failure, stable
//! from release to release and the anchor of its entry on the tool's errors page; the words a
//! person reads, which never show the code; and, for a mistyped word, the line again with the close
//! name in its place, to copy. Each tool lists its own codes; the command line raises the few in
//! [`RAISED`], which every tool's list has.

/// A command that isn't one the tool has.
pub const UNKNOWN_COMMAND: &str = "unknown-command";
/// An option the tool doesn't have.
pub const UNKNOWN_OPTION: &str = "unknown-option";
/// A value an option doesn't take, or none where it needs one.
pub const OPTION_VALUE: &str = "option-value";
/// An option the tool has, given to a command that doesn't take it.
pub const OPTION_NOT_TAKEN: &str = "option-not-taken";
/// A directory with the build files of more than one edition, and no `--edition` to choose.
pub const BOTH_EDITIONS: &str = "both-editions";

/// Every code the family's command line raises itself.
pub const RAISED: &[&str] = &[
    UNKNOWN_COMMAND,
    UNKNOWN_OPTION,
    OPTION_VALUE,
    OPTION_NOT_TAKEN,
    BOTH_EDITIONS,
];

/// Why a tool couldn't run: the kind of failure, by its code, and what a person reads after the
/// tool's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    /// As the event and the errors page write it: `unknown-option`.
    pub code: &'static str,
    /// What a person reads after the tool's name.
    pub message: String,
    /// A word of the command line, and the close name to write in its place: the line, so
    /// corrected, follows the message, once the line is known.
    pub correction: Option<(String, String)>,
}

impl Failure {
    /// The failure `code` names, in `message`'s words.
    pub fn new(code: &'static str, message: impl Into<String>) -> Failure {
        Failure {
            code,
            message: message.into(),
            correction: None,
        }
    }

    /// The failure, with `typed`, a word of the command line or part of one, to be corrected to
    /// `instead` in the line that follows it.
    pub fn correcting(mut self, typed: &str, instead: &str) -> Failure {
        self.correction = Some((typed.to_string(), instead.to_string()));
        self
    }

    /// The failure with its correction made in `args`, the line as typed after `tool`, as the line
    /// to copy that ends its message; as it was when the word isn't in the line.
    pub fn corrected(mut self, tool: &str, args: &[String]) -> Failure {
        if let Some((typed, instead)) = self.correction.take() {
            if let Some(line) = corrected_line(tool, args, &typed, &instead) {
                self.message = format!("{}\n{line}", self.message);
            }
        }
        self
    }
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// The line `args` after `tool`, with `typed` corrected to `instead`: the word itself, or one part
/// of a word such as `--operators=a,b` or `--format=x`. `None` when the word isn't in the line.
pub fn corrected_line(tool: &str, args: &[String], typed: &str, instead: &str) -> Option<String> {
    let at = args
        .iter()
        .position(|arg| arg == typed || arg.split(['=', ',']).any(|part| part == typed))?;
    let with = if args[at] == typed {
        instead.to_string()
    } else {
        let (option, list) = args[at].split_once('=').unwrap_or(("", &args[at]));
        let list: Vec<&str> = list
            .split(',')
            .map(|part| if part == typed { instead } else { part })
            .collect();
        if option.is_empty() {
            list.join(",")
        } else {
            format!("{option}={}", list.join(","))
        }
    };
    Some(crate::command_line::line(tool, args, at, &with, 0))
}

/// What a panic says, and where it was: `index out of bounds` and `, at src/engine.rs:12`.
pub fn panicked(panic: &std::panic::PanicHookInfo<'_>) -> (String, String) {
    let payload = panic.payload();
    let said = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("a panic");
    let place = panic.location().map_or(String::new(), |at| {
        format!(", at {}:{}", at.file(), at.line())
    });
    (said.to_string(), place)
}

/// A panic said as a bug in `tool`, with what it said, where, and where to report it: the tool's
/// issues.
pub fn internal_message(tool: &str, said: &str, place: &str, issues: &str) -> String {
    format!(
        "internal error: {said}{place}. That's a bug in {tool}, not in your code. To report it, \
         with the error above:\n  {issues}"
    )
}

/// How sure the tool is of a command it offers, as a compiler grades a suggestion: `exact` runs as
/// it is; `placeholders` has a part to fill in, `<…>`; `maybe` is a guess at what was meant, a
/// close name, for a person or an agent to check before running it.
pub fn applicability(command: &str, message: &str) -> &'static str {
    let guessed = offered(message).into_iter().any(|name| {
        command.split(' ').any(|word| {
            word == name
                || word.starts_with(&format!("{name}="))
                || word.ends_with(&format!("={name}"))
        })
    });
    if command.contains('<') || command.contains('…') {
        "placeholders"
    } else if guessed {
        "maybe"
    } else {
        "exact"
    }
}

/// The close names `message` offers: `There's one called --format.`, `There's a package called
/// shop, in crates/shop.`, without their punctuation; for a package, its directory too.
fn offered(message: &str) -> Vec<&str> {
    let mut names = Vec::new();
    for lead in [
        "There's one called ",
        "There's a package called ",
        "There's a directory called ",
    ] {
        for (_, rest) in message
            .match_indices(lead)
            .map(|(at, _)| message.split_at(at + lead.len()))
        {
            let name = rest.split(['.', ',', ' ', '\n']).next().unwrap_or_default();
            let name = name.trim_end_matches(':');
            names.push(name);
            if let Some((_, after)) = rest.split_once(", in ") {
                names.push(after.split(['.', ' ', '\n']).next().unwrap_or_default());
            }
        }
    }
    names.retain(|name| !name.is_empty());
    names
}

/// The commands `message` ends in: each line of it set in by two spaces that runs one of `tools`,
/// each as a command line starts with it (the tool's own name, `git `, and a build tool's).
pub fn help_among(message: &str, tools: &[&str]) -> Vec<String> {
    message
        .lines()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|line| !line.starts_with(' '))
        .filter(|line| tools.iter().any(|tool| line.starts_with(tool)))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tool's tools, as the help reads them.
    const TOOLS: &[&str] = &["tool ", "make ", "git "];

    fn words(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    #[test]
    fn a_panic_is_said_as_a_bug_with_where_to_report_it() {
        let said = internal_message("tool", "index out of bounds", ", at src/a.rs:12", "issues");
        assert!(said.starts_with(
            "internal error: index out of bounds, at src/a.rs:12. That's a bug in tool"
        ));
        assert!(said.ends_with("with the error above:\n  issues"));
    }

    #[test]
    fn a_correction_ends_the_message_with_the_line_to_copy() {
        let failure = Failure::new(UNKNOWN_COMMAND, "no rnu")
            .correcting("rnu", "run")
            .corrected("tool", &words("rnu ."));
        assert_eq!(failure.message, "no rnu\n  tool run .");
        assert_eq!(failure.correction, None);
        let part = Failure::new(OPTION_VALUE, "no b")
            .correcting("b", "c")
            .corrected("tool", &words("run --pick=a,b"));
        assert_eq!(part.message, "no b\n  tool run --pick=a,c");
        let absent = Failure::new(OPTION_VALUE, "no z")
            .correcting("z", "y")
            .corrected("tool", &words("run"));
        assert_eq!(absent.message, "no z");
    }

    #[test]
    fn each_code_raised_has_a_name_of_its_own() {
        let mut names = RAISED.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), RAISED.len());
    }

    #[test]
    fn each_command_says_whether_it_runs_as_it_is() {
        let placeholder = "there's no project here.\nGo to your project:\n  tool run <dir>";
        assert_eq!(help_among(placeholder, TOOLS), ["tool run <dir>"]);
        assert_eq!(applicability("tool run <dir>", placeholder), "placeholders");
        let red = "t fails on its own.\nTo run it alone:\n  make test T=t";
        assert_eq!(help_among(red, TOOLS), ["make test T=t"]);
        assert_eq!(applicability(&help_among(red, TOOLS)[0], red), "exact");
        let near = "x isn't one. There's one called y. To see them:\n  tool list .";
        assert_eq!(applicability("tool list .", near), "exact");
        assert_eq!(applicability("tool show y .", near), "maybe");
        let package = "there's no directory shpo.\nThere's a package called shop, in crates/shop.";
        assert_eq!(applicability("tool run crates/shop", package), "maybe");
    }
}
