- **`mutastic.yaml` reads a folded value.** `reason: >-` with the reason on the lines under it, as
  YAML folds them, stopped with "a test to leave out is `- test: <name>`, then `reason: …`", so a
  long reason had to sit on one line past the width. A folded value (`>` or `>-`) now reads as one
  line, as in the Java edition; a literal `|` is refused, saying to fold it.
