- **The commands' bodies are in the editions' core.** `run`, with its records, watch, reports,
  `--from-shards` and `--fail-on-new`; `next`; `verify`; `explain`; `ignore`, with `--propose`,
  `--accept`, `--remove` and `--prune`; and `baseline` move to `mutastic-core`'s `command`, so
  every edition's commands say and keep the same. An edition gives what only it knows through
  `command::Commanding`: the hash of its code under test and of the build's arguments, the files
  and lines `--at` names, its notes after a run, and a split run put back together. Nothing
  mutastic prints or writes changes.
