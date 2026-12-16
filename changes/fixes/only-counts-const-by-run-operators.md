- **A run by id counts the const code it leaves out as a whole run does.** `run --only`, `verify`
  and `explain` find a mutant by its id under every operator, and counted the const code left out
  under every operator too: a crate whose whole run left nothing out said `not mutated: const (8)`
  for a `[0u8; 48]` only a stronger operator mutates. The count, and code the build doesn't have,
  is now the run's operators' alone.
