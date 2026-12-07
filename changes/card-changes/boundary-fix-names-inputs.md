- **A boundary card's fix names an input only where the compared side is one.** It said `test
  read() with digits.len() = 9` of an expression, and named locals the same way, as if a test
  could pass them. It now names an input only when the side is a parameter, or a field reached from
  one, that the function neither assigns nor shadows, and the other side a constant; anywhere else
  it says the comparison: `add a test of read() where digits.len() equals 9, and assert the
  result`. The contract's decision 78.
