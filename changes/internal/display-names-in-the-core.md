- **mutastic-core carries a test's display name to every place that names a catching test.** An
  edition whose test library gives a test a name to be shown by, Swift Testing's `@Test("…")`,
  sets it on the `Test` it lists, and the core names the test that caught a mutant beside it:
  ` ("…")` in the text formats, `verify` and `explain`, as the edition's language writes a string
  literal, and `caughtByDisplayName` in the events, `mutation.json` and a share's events (decision
  83). libtest gives a test none, so the Rust edition's output is as it was.
