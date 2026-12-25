- **A `cfg!(…)` forced to the value it already has is skipped as `equivalent:`.** On a Mac
  `cfg!(target_os = "macos")` made always true is the same program, so no test could catch it. It
  was skipped for `cfg!(debug_assertions)` alone; now it is for any `cfg!` whose value the build
  says, the target's and the features' too. The one forced the other way still runs. Scores can go
  up; no id changes.
