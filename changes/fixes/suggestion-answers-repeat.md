- **A suggested test no longer pins a clock's answer.** A function whose answer is mostly the
  same, as one reading the clock's nanoseconds can be, could pass the probe's check as fixed, and
  the card suggested a test that failed with no mutant in. The input a suggestion is for is now
  probed again on its own, as the code is and with the mutant in, and the suggestion is kept only
  when both say the same again (#312).
