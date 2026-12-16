- **A suggested test goes in the covering test's own module.** When the test that reaches a missed
  mutant was in a module nested in the test module, `tests::taxes::touches_tax`, the card still
  said `// in mod tests` (the agent format's `test to add in mod tests:`, and `testClass` in the
  events). It now names `mod tests::taxes`, as the Java edition names a nested test class, and the
  test calls the function by the path it needs from there.
