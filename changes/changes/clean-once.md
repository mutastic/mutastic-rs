- **A selection's check without the mutant runs once, unless order can change a result.** The
  check of decision 39 ran each selection that caught anything up to 3 times with no mutant in,
  until its catching tests failed there, so every real catch cost 3 more runs of its tests:
  base64's corpus share took 345 s, where 137 s did without it, and every result was the same. Now
  it runs once, and up to 3 times only in a run whose tests depend on their order (decision 40),
  or that has a flaky or watched test. base64's share takes 242 s.
