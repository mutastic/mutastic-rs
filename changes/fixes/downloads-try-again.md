- **A download that meets a busy server is tried again.** GitHub answering with a 429 or a 5xx for
  a moment ended the installers, `install.sh` and `install.ps1`, and the fetch of the Java or Swift
  edition, which could then say the release had no `SHA256SUMS` when it does. Each now asks up to
  three more times, a second or more apart.
