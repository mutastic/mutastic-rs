- **The installer's last words name Swift projects too.** On macOS and Linux, `install.sh` ended
  with "in a Cargo, Maven or Gradle project: mutastic run", though `mutastic` runs a SwiftPM package
  or an Xcode project too, fetching the Swift edition the first time. It now says so. On Windows,
  where the Swift edition doesn't run, both installers say a Swift project runs in WSL.
