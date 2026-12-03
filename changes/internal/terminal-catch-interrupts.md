- **The terminal kit can catch Ctrl-C for another tool.** `tastic_terminal::catch_interrupts` lets
  a tool stop itself on the first Ctrl-C or kill and say what it found, a second ending it at once,
  and `tab_progress_for` reads the tool's own variable in place of `MUTASTIC_TERM_PROGRESS`.
  proptastic's `fuzz` uses both; mutastic's behaviour is unchanged.
