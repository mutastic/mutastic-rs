- **The reports are in the editions' core.** The human, agent and `jsonl` formats, `next`'s
  queue, `mutation.json` and its page, SARIF and GitHub's annotations move to `mutastic-core`'s
  `report`, so every edition's reports say the same in the same words. What only an edition knows
  it gives through `report::Reporting`: the Rust edition's operators' docs and arid rules, the
  arguments given to Cargo, rstest's cases and the property tests' frameworks, where a test is
  written, the statement a change is in, the suggested tests, and rustc. The report page is
  vendored into the core. Nothing mutastic prints or writes changes.
