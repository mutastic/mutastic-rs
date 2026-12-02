- **mutastic's run on itself passes its baseline on GitHub Actions.** The samples tests' own runs
  of mutastic saw `GITHUB_ACTIONS` and printed annotations among the events they read, so every
  share failed before any mutant. The workflow turns that off, as the test workflow already does.
