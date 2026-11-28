- **`run-started` comes before the build's `phase-finished`** in `--format=jsonl`, as the Java
  edition writes them: the run is named before its first timed phase ends. It came after.
