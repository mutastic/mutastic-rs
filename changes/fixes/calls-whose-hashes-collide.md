- **Calls of two functions are no longer lost to each other's hash.** The coverage pass skips a
  call it has seen before by a hash of the function's number and the values, and the number went
  through the same rotate as the values: a call of one function hashed as a call of another with a
  value a few bits away, and wasn't recorded. A test calling `weekend` and `day_of_week` on each
  day in turn recorded neither for days 64 to 127, 192 to 255 and so on, so the inputs a card shows
  skipped those days. The number is now mixed before the values go in, and the hash after, and
  every day is recorded.
