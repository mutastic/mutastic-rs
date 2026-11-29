- **A check that only stops the program when a C call failed is arid, `mutastic:c-results`.**
  `if rc != 0 { panic!(..) }` right after `let rc = unsafe { libc::close(fd) };`, or with the call
  in the condition, compared with a constant: no test can make the C library fail there, so its
  comparison's mutants, and the branch that stops the program, are skipped as `arid: only checks a
  C call's result`. A C call is one through `libc::`, a name `use libc::…` brings in, or a function
  an `extern` block declares. The call's arguments, and the statement that makes it, stay counted.
  It moves a score only with `--unsafe=enclosing` or `all`, as a function holding an `unsafe` block
  is otherwise left alone; the corpus has no such check. `mutate:` with `arid:
  [mutastic:c-results]` brings it back. See
  [Arid rules](https://docs.mutastic.io/reference/arid/#c-results).
