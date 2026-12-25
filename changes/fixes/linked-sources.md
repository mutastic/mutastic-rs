- **A package with a source that's a symbolic link builds.** mutastic's copy left links out, so a
  linked file or directory stopped a run with "file not found for module". The copy now has what
  each link leads to as files of its own, and your files are only ever read.
