- **The false-catch guard runs each catching test on its own on the workers.** After the mutants,
  every test that caught one runs alone with no mutant in, to tell a test that fails anyway; those
  runs went one after another. An edition whose every run is a process of its own took minutes
  for it: a Kingfisher run checked for 8 minutes 53 seconds. What the guard finds is the same.
