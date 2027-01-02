- **`mutastic doctor` says what's wrong with a project's setup and tests, and what fixes each.** It
  reads `mutastic.yaml`, what's in `.mutastic`, a coding agent's notes and the last full run: a
  configuration no run can read, tests that run code without checking it, code no test reaches, a
  baseline to prune, agent notes from an older release. It builds nothing, runs no test and changes
  nothing. Only what's broken fails the command. `doctor:` in `mutastic.yaml` skips a check, with a
  reason. A run points to it when it took ten minutes or more, or when its score is low for code no
  test reaches, and doctor then says which tests are slow or which functions to test first.
  See [Ask mutastic doctor](docs/troubleshooting.md#ask-mutastic-doctor)
  ([mutastic issue 561](https://github.com/mutastic/mutastic/issues/561)).
