//! Whether a coding agent runs mutastic, from the variables its harness sets in its shell
//! (decision 75): with one there and no format asked for, the format is the agent's, and progress
//! comes as lines. `MUTASTIC_AGENT=1` says an agent runs it anywhere else, and `MUTASTIC_AGENT=0`
//! says none does, where a harness's variable is set but a person reads the output.
//!
//! Each question is asked of an environment given as a lookup, so a test can ask it of any; the
//! process's own is [`process`].

#![expect(
    clippy::disallowed_methods,
    reason = "reads the variables a coding agent's harness sets"
)]

/// The variables a coding agent's harness sets in its shell: any one of them picks the agent
/// format, unless `MUTASTIC_AGENT=0`.
pub const HARNESSES: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE",
    "AI_AGENT",
    "GEMINI_CLI",
    "CODEX_SANDBOX",
    "CODEX_THREAD_ID",
    "OPENCODE",
    "CURSOR_AGENT",
    "COPILOT_AGENT",
    "COPILOT_CLI",
    "AUGMENT_AGENT",
    "JUNIE_DATA",
];

/// Variables an agent's environment sets that can be set where a person types too: they change
/// only progress, which then comes as lines, never the format.
pub const PROGRESS_ONLY: &[&str] = &["REPL_ID", "GOOSE_PROVIDER"];

/// The variable that says so either way: `1` an agent runs mutastic, `0` none does.
pub const AGENT: &str = "MUTASTIC_AGENT";

/// A variable's value in an environment, or `None` when it isn't set.
pub type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The process's own environment, as an [`Env`] reads it.
pub fn process(name: &str) -> Option<String> {
    std::env::var_os(name).map(|value| value.to_string_lossy().into_owned())
}

/// Whether the format is the agent's when none is chosen: `MUTASTIC_AGENT=1`, or a variable a
/// coding agent's harness sets ([`HARNESSES`]), unless `MUTASTIC_AGENT=0`.
pub fn agent_format(env: Env) -> bool {
    match env(AGENT).as_deref() {
        Some("1") => true,
        Some("0") => false,
        _ => HARNESSES.iter().any(|name| env(name).is_some()),
    }
}

/// Whether progress is for an agent, which reads it after the fact, as lines: whenever the format
/// is the agent's ([`agent_format`]), and where a variable only progress reads
/// ([`PROGRESS_ONLY`]) is set, unless `MUTASTIC_AGENT=0`.
pub fn agent_progress(env: Env) -> bool {
    agent_format(env)
        || (env(AGENT).as_deref() != Some("0")
            && PROGRESS_ONLY.iter().any(|name| env(name).is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env<'a>(set: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            set.iter()
                .find(|(each, _)| *each == name)
                .map(|(_, value)| (*value).to_string())
        }
    }

    #[test]
    fn each_harness_picks_the_agent_format() {
        for harness in HARNESSES {
            assert!(agent_format(&env(&[(harness, "1")])), "{harness}");
            assert!(agent_progress(&env(&[(harness, "")])), "{harness}");
        }
    }

    #[test]
    fn nothing_set_is_a_person() {
        assert!(!agent_format(&env(&[])));
        assert!(!agent_progress(&env(&[])));
    }

    #[test]
    fn mutastic_agent_says_so_either_way() {
        assert!(agent_format(&env(&[(AGENT, "1")])));
        assert!(!agent_format(&env(&[(AGENT, "0"), ("CLAUDECODE", "1")])));
        assert!(!agent_progress(&env(&[(AGENT, "0"), ("CLAUDECODE", "1")])));
        assert!(!agent_progress(&env(&[(AGENT, "0"), ("REPL_ID", "x")])));
        // Neither 1 nor 0: the harness's variable decides.
        assert!(agent_format(&env(&[(AGENT, "yes"), ("AI_AGENT", "x")])));
        assert!(!agent_format(&env(&[(AGENT, "yes")])));
    }

    #[test]
    fn a_variable_a_person_can_have_changes_only_progress() {
        for name in PROGRESS_ONLY {
            assert!(!agent_format(&env(&[(name, "x")])), "{name}");
            assert!(agent_progress(&env(&[(name, "x")])), "{name}");
        }
    }
}
