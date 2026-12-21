- **A process a test leaves running no longer holds the run.** Once a test process ended, its
  run read its output to the end of the pipe, and a process the test had started and left running,
  a server or a build, held the pipe open for as long as it ran. A test that leaves a `sleep 90`
  behind took 90 seconds a run; one that never ends held the run forever, past every limit, on one
  mutant. A run now ends with its test process, passed, failed or timed out as before, and keeps
  what it printed. A test process stopped for time is now stopped with every process it started
  before any is killed, so none starts another between the look and the kill.
