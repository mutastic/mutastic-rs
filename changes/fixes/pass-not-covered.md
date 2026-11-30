- **A pass doesn't say every mutant was caught when some aren't covered.** A run that missed
  none but had mutants no test reaches, and passed its threshold, said `Every mutant was caught.`,
  though none of those was. It says `Every mutant was caught.` only when each one was, and
  otherwise counts the missed and the not covered, as a failing run does: `0 missed, 3 not
  covered, with no threshold set.`, as the Java edition says it. The Swift edition takes it from
  the core.
