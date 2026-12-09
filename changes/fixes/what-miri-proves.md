- **[Unsafe code](https://docs.mutastic.io/rust/concepts/unsafe/#when-to-use-miri) says what a
  Miri run proves.** It said Miri tells a missed mutant from undefined behaviour that didn't show,
  but Miri checks only the runs the tests make, on the code it's given: on the code as it is it
  says nothing of a mutant. The page now says an error is undefined behaviour found, a clean run is
  none found in those runs, and that a mutant's change has to be made by hand to check it.
