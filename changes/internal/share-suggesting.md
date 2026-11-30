- **Finding a suggested test is the core's.** `mutastic_core::suggest` has the candidates (the
  constants near a change and either side, the values tests passed, a few small numbers), the
  constants on a line, a condition's edge, and the probe's files and first difference, so the Swift
  edition finds a suggested test as this one does. An edition gives its literals and types
  (`Numbers`), runs its own probe, and names a failed call (`panics`). What this edition suggests
  doesn't change.
