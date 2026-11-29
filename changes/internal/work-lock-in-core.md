- **The run lock is the core's.** A run holds `target/mutastic/lock` until its process ends, and a
  second run on the package waits for it, saying so once, as before; the lock moves from the Rust
  edition into the core, so every edition holds it (decision 41), and a run's coverage files are
  cleared as its coverage pass starts, so one a run stopped midway left is never read.
