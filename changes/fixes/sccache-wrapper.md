- **A run with sccache as the rustc wrapper builds.** sccache refuses every compile while Cargo's
  incremental compilation is on, which mutastic turned on for its build, so with sccache as
  `RUSTC_WRAPPER` or `build.rustc-wrapper` every run failed before it built anything. mutastic now
  builds without it when sccache is the wrapper, and says so in a note at the end of the run;
  `MUTASTIC_INCREMENTAL` set still decides. See `docs/troubleshooting.md`.
