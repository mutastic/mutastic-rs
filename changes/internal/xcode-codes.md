- **The core has the Swift edition's Xcode refusal codes.** `failure::Code` gains
  `scheme-ambiguous`, `xcode-too-old`, `runner-failed`, `resolve-failed` and
  `apple-only-on-linux`, listed apart in `Code::XCODE`, and `Code::exit` gives a code's status by
  the Rust rule: 3 for `red-baseline`, 2 for the rest. The Rust edition never raises them, so its
  errors page and everything it prints stay the same.
