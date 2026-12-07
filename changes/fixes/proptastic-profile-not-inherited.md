- **A proptastic profile set for your own runs no longer changes how mutants are judged.** Every
  test process inherited `PROPTASTIC_PROFILE` and `PROPTASTIC_TRIES` from the shell or CI that ran
  mutastic, so a nightly profile drew ten times the tries: it caught mutants a plain run missed,
  and made every run slower. The coverage run, the baseline and each mutant's run now use
  proptastic's `local` profile and its own tries, with `PROPTASTIC_REDRAWS=0`, as the check of
  which values mattered only adds to a failure's report. Shrinking is still as you have it.
