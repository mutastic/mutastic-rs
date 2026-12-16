- **Recording a call allocates nothing in the code under test.** A test holding a hot path to no
  allocations, with a counting allocator, failed in the coverage pass, and the run stopped saying
  it fails without any mutant: each call not seen before on its thread formatted its line into a
  `String` kept in a set, and the first call on a thread made a 64 KB table. The calls seen are
  now kept in a fixed table shared by every thread, and each line is written from a buffer on
  the stack, the file opened before `main`. The lines written, and so the inputs seen, are the
  same.
