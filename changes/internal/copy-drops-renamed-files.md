- **A test holds the copy to the workspace after a rename.** A source renamed or deleted since the
  last run is gone from `target/mutastic`'s copy, as mutastic-swift's copy lacked until a run after
  a rename failed there.
