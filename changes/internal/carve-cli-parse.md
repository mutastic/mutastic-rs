- **The command line is read in the editions' core.** The options a command takes, each value
  checked as its option takes it, the words that aren't options, the variables that stand in for
  options, the directory a command runs in, `mutastic.yaml`, `--help` and the answer to a mistyped
  word move to `mutastic-core`'s `cli`, so every edition's options, errors and corrections say the
  same. An edition gives what only it knows through `cli::Parsing`: its default operators, its own
  commands and options (Rust's `build` and `--unsafe`), how a directory names its project, and what
  it reads of `mutastic.yaml` besides. Nothing mutastic prints or takes changes.
