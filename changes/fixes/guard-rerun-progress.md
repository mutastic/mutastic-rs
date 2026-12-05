- **The progress line says how far the checking phase has got.** It said `checking` and
  nothing more while each catching test ran again on the unmutated code and, once one turned out to
  fail on its own, every mutant it reached ran again: hours on a large project, with no sign the
  run was alive. Each is now a step of its own, named and counted, as is running again what a
  likely flaky test reached; and the line's count of missed mutants is the run's, not the step's
  total.
