- **`just release-prepare --refresh X.Y.Z` brings a release branch up to main.** It merges main in,
  keeping what was edited by hand on the branch, gathers the release's section again with main's new
  entries, writes again what the release commit writes from the tree, and pushes, so the pull
  request stays open and nothing is force-pushed.
