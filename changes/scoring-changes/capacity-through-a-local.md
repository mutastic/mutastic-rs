- **A capacity worked out into a local first is arid too.** `let len = msg.len() + 2;` then
  `String::with_capacity(len)` only sizes the string, as the same sum written in the call does,
  so its mutants are skipped as `arid: only sizes a collection's first allocation`. That holds
  only when the capacity call is the local's one use: a local used again, named again by a later
  `let`, or mentioned in a macro, a format string's `{len}` among them, still counts. anyhow's
  score rises from 73.8% to 80.4%.
