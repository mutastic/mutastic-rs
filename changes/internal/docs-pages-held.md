- **Each docs page's copy of its output is its capture.** The site shows a page's output from its
  capture, and GitHub the page's own copy, which had drifted on 98 of 154 blocks, most missing the
  card's `= operator` line. `every_output_block_is_its_capture` now fails a copy that isn't its
  capture, and `just docs-output` writes the copies after the captures.
