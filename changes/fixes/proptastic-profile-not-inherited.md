- **Your proptastic settings no longer change how mutants are judged.** Every test process
  inherited proptastic's settings from the shell or CI that ran mutastic: a nightly profile drew
  ten times the tries, catching mutants a plain run missed and slowing every run, and a budget, a
  looser certainty or shrinking off could miss mutants a plain run caught. The coverage run, the
  baseline and each mutant's run now use proptastic's `local` profile with its own tries and
  certainty, no budget, shrinking on, and `PROPTASTIC_REDRAWS=0`, since the check of which values
  mattered only adds to a failure's report.
