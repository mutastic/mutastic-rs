- **A test that checks what proptest shrank a failure to no longer catches every mutant.** A
  mutant's run set `PROPTEST_MAX_SHRINK_ITERS=0`, but the false-catch guard's run of the unmutated
  code didn't, so a test that catches a property's failure and checks the smallest failing input
  failed on every mutant it reached and passed on its own: each was counted as caught. Every
  framework now shrinks as you have it in every run, as proptastic already did, and a card names
  the input it shrank to in a full run too, not the first that failed. A caught mutant's tests take
  as long as your shrinking does.
