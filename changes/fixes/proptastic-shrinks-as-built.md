- **A test that checks what proptastic shrank a failure to no longer catches every mutant.** A
  mutant's run set `PROPTASTIC_SHRINK=false`, but the false-catch guard's run of the unmutated code
  didn't, so a test that catches a property's failure and checks the smallest counterexample, as
  proptastic's own tests do, failed on every mutant it reached and passed on its own: each was
  counted as caught. proptastic now shrinks as you have it in every run, and a card names the
  input it shrank to in a full run too.
