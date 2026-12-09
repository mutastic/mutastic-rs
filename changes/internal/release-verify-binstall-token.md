- **Release verify's binstall job asks GitHub's API with the run's token, and finds the Java
  edition's sample test where 1.5.1 moved it.** On macOS, binstall's unauthenticated request for
  the release was refused (403) and timed out, so `cargo binstall` failed there for 1.5.1; and the
  install jobs looked for `PricingSampleTest` in `src/test`, which Java 1.5.1 moved to
  `src/integrationTest`.
