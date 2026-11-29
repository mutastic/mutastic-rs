- **A test that fails in the coverage pass runs again on the workers.** Each is still run up to
  three times, stopping at its first pass, and judged flaky or failing as before; the tests run
  side by side rather than one after another, which an edition whose every run is a process of its
  own, as the Swift edition's Xcode runs are, waited minutes on. Nothing mutastic prints changes.
