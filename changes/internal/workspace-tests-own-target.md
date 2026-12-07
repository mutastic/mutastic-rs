- **The workspace tests pass under a shared `CARGO_TARGET_DIR`.** Two of them wrote their copies
  to one directory there, side by side, and one removed the other's files.
