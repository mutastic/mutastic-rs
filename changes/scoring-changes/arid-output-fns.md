- **A call to the crate's own function that only writes output is skipped as arid.**
  `log_saved(id);`, whose body is only `println!("saved {id}")`, had its macro skipped but its call
  counted at every call site. The statement is now skipped too, as `arid: only calls a function that
  only writes output`, and a change to a value only it's given, as `arid: only feeds a function that
  only writes output`, as the Java edition does for a method. The function returns `()`, isn't
  `async`, `unsafe`, `const` or a trait's, and its body is only output macros, plain `let`s, an `if`
  on a plain value around only those, or calls of other such functions. It's called by a path or on
  `self`, with values that have no side effect, and no `use` from outside the crate brings in its
  name. `mutate:` with `arid: [mutastic:output]` brings it back. See [Arid
  rules](https://docs.mutastic.io/reference/arid/#output).
