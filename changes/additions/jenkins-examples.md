- **The docs show Jenkins too.** One run across CI jobs has a declarative `Jenkinsfile` that runs
  the shares side by side with `matrix` and `stash` and puts them together
  (`docs/concepts/how-a-run-works.md`), and Code scanning reads `mutation.sarif` with Jenkins'
  Warnings NG plugin (`docs/reference/reports.md`), against the target branch's build that
  `discoverGitReferenceBuild()` finds, so a pull request's new issues are its own (#324).
