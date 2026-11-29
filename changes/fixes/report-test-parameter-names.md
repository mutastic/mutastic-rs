- **The HTML report shortens test names before their parameters.** The page the Rust edition
  shares with the Java edition cut a test id at its last `.`, `::` or `#` anywhere in it, so a test
  id with a `.` in a parameter list showed only the part after it. It now reads the name from
  before the parameters, and the tests that ran a mutant show their parameter types by their
  simple names. Rust test names, `tests::big_orders`, show as before: `big_orders`.
