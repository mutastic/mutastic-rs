- **Const code is named as left out.** A `const fn`'s body, a `const` or `static` value, a const
  block or argument, an enum's discriminant and an array's length are worked out when the crate
  compiles, so a run can't switch them and they get no mutants; the run didn't say so, and a crate
  with much const code looked better tested than it is. The summary's `Left out` row, the agent
  format and `mutants` now say ``not mutated: const (9), in `next_id` (2), …``, the items with the
  most first, and `run-finished`'s `notMutated` has `const` and `constIn`. They stay out of the
  score. See
  [Const code has no mutants](https://docs.mutastic.io/rust/troubleshooting/#const-code-has-no-mutants).
