- **The installer finishes in a container, where `SHELL` isn't set.** A `docker run`, or a Docker
  agent in CI, sets no `SHELL`, and the installer stopped with exit 2 once mutastic was installed,
  as it read `SHELL` to choose the line that puts `~/.local/bin` on the PATH. It now gives the line
  for any shell. With no `HOME` either, as under `env -i`, it says to set it, or `MUTASTIC_HOME` and
  `MUTASTIC_BIN_DIR`, rather than stopping at it.
