- **`just release-status X.Y.Z` shows every release gate, and `release-prepare` refuses early.**
  release-status reads, through `gh` alone, the Java edition's Nightly, both editions' corpus and
  the Java one's on the candidate, both candidates, the release pull requests' checks, the
  environments, the `release tags` rulesets, Central's month and the contract's pending entries,
  one line a gate; mutastic keeps the same script. `release-prepare` now runs
  `scripts/release-preflight.sh` first, which refuses on a `release` environment with no reviewer
  (1.4.0's publish was refused so, after a 40-minute build), one deploying from more than `v*`
  tags, or a missing tag ruleset or secret. Both are tested against a stand-in for `gh`.
