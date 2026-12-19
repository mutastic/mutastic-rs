- **The docs, held to the editions' contract.** `just docs-check` (`scripts/docs-check.sh`) runs
  the contract's shared docs check at the newest pin: the files every edition has, the README's
  headings, links and output, CONTRIBUTING's headings and the latest release in the changelog. CI
  runs it on every change, with `just doc`, the crates' API reference built with every warning an
  error, and the release check runs it too. The README's card is the one mutastic prints now, with
  its `= operator` line, and the contract is pinned past the events schema's
  `caughtByDisplayName`, which the Rust edition takes and doesn't yet give.
