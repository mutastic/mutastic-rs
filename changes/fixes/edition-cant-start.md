- **An edition that can't start exits 2, saying why, not 1.** `mutastic` handed a Swift or Java
  project to its edition, and one that couldn't start, such as the Swift edition on a Linux with an
  older glibc than it was built for, ended the run with the loader's 1: the status of a score below
  the threshold, so CI read a broken install as a low score. The Swift edition is now run once with
  `--version` first, and a Java edition just fetched likewise; one that can't start stops the run
  with exit 2 and what the system said, and a Java edition that can't isn't kept.
