- **A coding agent's harness gets the agent format.** With no `--format` or `MUTASTIC_FORMAT`,
  the format is `agent` when a variable an agent's harness sets is there (`CLAUDECODE`,
  `CLAUDE_CODE`, `AI_AGENT`, `GEMINI_CLI`, `CODEX_SANDBOX`, `CODEX_THREAD_ID`, `OPENCODE`,
  `CURSOR_AGENT`, `COPILOT_AGENT`, `COPILOT_CLI`, `AUGMENT_AGENT` or `JUNIE_DATA`), as with
  `MUTASTIC_AGENT=1`; `MUTASTIC_AGENT=0` says no agent runs it (mutastic decision 75).
