- **A boundary the test before it already decides is skipped as `equivalent:`.** In `a > 0 || a >
  2`, `a > 2` made `a >= 2` differs only when `a` is 2, where `a > 0` already holds, so no test
  could catch it. The same goes for an `&&` whose earlier test fails at the edge. Proved from the
  source, for a whole number that can't change compared with an integer literal; the Java edition
  has it too (mutastic/mutastic#429). Scores can go up; no id changes.
