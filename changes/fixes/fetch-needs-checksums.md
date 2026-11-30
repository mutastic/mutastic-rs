- **A release with no checksums isn't fetched.** The Java edition's fetch, and now the Swift
  edition's, checked a download against its release's `SHA256SUMS` only when the release had one,
  and kept and ran it unchecked when it didn't. A release without one is now refused, with why:
  `the Java edition 1.5.9 release has no SHA256SUMS to check its download against, so it wasn't
  fetched`.
