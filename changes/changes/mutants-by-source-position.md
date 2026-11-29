- **`mutants` lists its mutants by their place in the source.** By file, then line, then column,
  as each line shows them, as the Java edition lists them; mutants at one place keep the order
  they were found in, and `--at` lists its lines' mutants the same way. Only the order changes:
  the mutants, their ids and what a run scores are as they were. They came in the order found, so
  a function's tail value came before its `if`.
