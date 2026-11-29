- **serde's `Visitor::expecting` and `Expected::fmt` are arid.** Each only writes what a failed
  deserialization expected into its error, as an `Err`'s text does, so their mutants are skipped
  as `arid: only an error's message`, as that text's are. The visitor's `visit_…` methods, and an
  `expecting` of a type's own, are still counted. A crate that implements them has fewer mutants
  and, as they were seldom caught, a higher score.
