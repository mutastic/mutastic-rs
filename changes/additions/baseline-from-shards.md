- **`mutastic baseline --from-shards=DIR`.** A baseline is taken, or with `--prune` pruned, from a run
  split into shares, from the results they kept, running no mutant, so a package whose run is
  longer than a CI job can take one in CI (mutastic decision 73).
