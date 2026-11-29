- **The Rust edition's run goes through the core's parts.** Reading the package, finding its
  mutants, the one build and running the tests are the core's `parts` traits, `ProjectReader`,
  `SiteFinder`, `Build` and `TestRunner`, as the Swift edition's are, so the core's run model is
  the one both editions are held to. A build's `Built` carries what an edition's build knows
  besides, Cargo's profile and the probes that compiled, and a test's `Outcome` and `Test` are the
  core's. Nothing mutastic prints or writes changes.
