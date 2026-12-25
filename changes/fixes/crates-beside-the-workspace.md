- **A workspace that depends on a crate beside it runs.** `shared = { path = "../shared" }` was looked
  for from mutastic's copy of the workspace, where there's no such directory, and Cargo stopped. The
  copy's manifests name a path that leaves the workspace from where it is.
