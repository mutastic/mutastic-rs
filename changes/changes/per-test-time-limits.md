- **A mutant's tests run one at a time stop at each test's own limit.** Near unsafe code, a
  mutant's tests run one at a time, and a test that hung ran to the whole group's limit, the sum
  of every test's: bytes' `m1523171c` took 3 minutes 13 seconds to time out. libtest names each
  test as it starts, so the run now stops at the running test's own limit, five times its own time
  and a second, once it's past the 10-second floor: 13 seconds. The group's limit and the ceiling
  still hold.
