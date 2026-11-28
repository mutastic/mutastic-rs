- **`mutastic.yaml` and the commands' declarations are in the editions' core.** Reading
  `mutastic.yaml`, with its rules, `extends:`, operators and the gate's, and the commands, their
  options, the environment and the exit codes, with `commands.json` and `commands.md` written from
  them, move to `mutastic-core`, so every edition reads the same file the same way and declares its
  commands in one shape. Each edition declares its own commands and options through
  `commands::Declaring`, and gives what only it knows of the configuration through
  `config::Configuring`: Rust's paths, its arid rules, its operators and their sets. Nothing
  mutastic prints or writes changes.
