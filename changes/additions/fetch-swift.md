- **The Swift edition is fetched the first time it's needed, as the Java edition is.** In a Swift
  package or an Xcode project with no Swift edition named or installed, mutastic fetches the
  release for this machine, `mutastic-swift-<version>-<target>.tar.gz` from the Swift edition's
  releases (`MUTASTIC_SWIFT_RELEASES` points elsewhere), checks it against the release's
  `SHA256SUMS`, and keeps it in `~/.mutastic/swift-<version>/` with its site finder beside it.
  Until a release is published, a Swift project is refused as before.
