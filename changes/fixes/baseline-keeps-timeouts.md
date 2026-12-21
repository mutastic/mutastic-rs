- **`--fail-on-new` no longer fails on a mutant that timed out when the baseline was taken.** A
  timeout counts as caught, so the baseline left it out, and on a faster machine the same mutant
  could finish with no test failing: a new miss, though nothing had changed. `mutastic baseline`
  now also writes the mutants that timed out, under `timeouts:`, and `--fail-on-new` says one that
  is missed now, `1 timed out in the baseline and is missed now: …`, without failing the run. A
  baseline taken before reads as it did; take it again to add its timeouts.
