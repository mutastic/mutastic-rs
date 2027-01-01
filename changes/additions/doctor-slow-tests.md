- **`mutastic doctor` names your slow tests, and says when a full run is too long for every pull
  request.** A few tests that take most of the tests' time slow every mutant they reach, so
  `slow-tests` names them. `long-run` shows when a full run takes ten minutes or more, with the
  command for pull requests and how often to run everything. Both go by the last full run, which now
  keeps its times. See [A few slow tests](docs/troubleshooting.md#a-few-slow-tests)
  ([mutastic issue 561](https://github.com/mutastic/mutastic/issues/561)).
