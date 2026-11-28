- **The parts an edition plugs into a run are traits in the editions' core.** `parts` names what
  the Swift edition implements for SwiftPM and Xcode: reading the project a command names
  (`ProjectReader`), finding its mutants (`SiteFinder`), building them all at once behind their
  switches and withdrawing the unviable (`Build`), and listing and running the tests with a mutant
  live, none, or the coverage recorded (`TestRunner`). A toy edition in the core's tests runs
  through them end to end. Nothing mutastic does changes.
