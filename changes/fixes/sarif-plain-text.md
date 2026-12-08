- **SARIF reads as plain text, and a rule's help no longer repeats it.** Jenkins' Warnings NG showed
  a result's message and a rule's descriptions with their Markdown backticks, and GitHub showed the
  descriptions' backticks too. Each `text` is now plain: a result's message has no `markdown`, which
  Warnings NG took before its text, and a rule's short description has none either. A rule's help
  was its full description again; it is now the link to the operator's section in the docs, on how
  to write the test that catches it (#322, #323).
