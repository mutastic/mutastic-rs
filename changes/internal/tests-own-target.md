- **The tests run each fixture's copy in its own `target`.** Under a `CARGO_TARGET_DIR`, as a
  developer's own or the one a run of mutastic on itself sets, every copy built into that one
  directory and shared mutastic's lock and run record there. Two tests on copies of `unreached` ran
  side by side, each waited for the other's lock and printed so, and both failed. The tests now run
  mutastic with no `CARGO_TARGET_DIR` of theirs, through `common::mutastic_command`.
