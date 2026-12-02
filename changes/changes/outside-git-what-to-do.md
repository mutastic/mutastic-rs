- **Outside git, `--since` and the gate say what to do instead.** They stopped with "--since
  needs a git repository" and nothing more. Now the message says whether git isn't installed, the
  directory isn't in a repository, or the repository has no commit yet, gives the commands that
  fix it, and ends in the command to run without git: yours without `--since`, or `mutastic run`
  in place of the gate. See [Errors](https://docs.mutastic.io/reference/errors/#git).
