- **Pull requests are held to mutastic on their own lines.** A new Mutants workflow runs mutastic,
  built from a pinned commit of main, on the lines a pull request or merge queue entry changes, in
  shares sized to its mutants, and its `mutants` check fails on a miss that isn't in the crate's
  baseline, now committed for every crate with its timeouts. `scripts/protect-main.sh` keeps
  main's required checks, `mutants` among them, and `--check` says whether main is protected as it
  says.
