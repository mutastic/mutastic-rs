- **`just start-here` says what the repository is, and `just run` needs no command or fixture.** A
  newcomer gets the problem mutastic solves, three commands to try, the main crates and what to read
  next, from `.github/start-here.txt`. `just run` runs mutastic on fixtures/pricing, as
  mutastic-swift does: the command is run unless the first word names another, and the fixture goes
  last unless an argument names a package, so `just run explain mb2f8ae57` works as typed. `just
  justfile-check` fails when the start-here text names a recipe or a path that isn't here, or a file
  shows a second run.
