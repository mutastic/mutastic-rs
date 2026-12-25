- **A module with a `#[path]` is found, mutated and built as Rust reads it:**
  - In a file like `src/a.rs`, the path is from `src`, not `src/a`. The module it names was left out
    of the run, and nothing said so. So were the modules of that module.
  - With `..` in the path, the module's mutants never went live, and its functions read as reached by
    no test.
  - One that leads outside the workspace stopped the run: `couldn't find file`. The run goes on now,
    and that file isn't mutated. An `include!`, `include_str!` or `include_bytes!` works the same way.
