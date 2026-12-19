- **A release's GitHub notes are written for the reader.** They were its section of CHANGELOG.md,
  every change in the words of someone working on mutastic. Each release now publishes
  `release-notes/X.Y.Z.md` instead, a few highlights written for the release commit, benefit first
  and with no pull request or decision numbers, then a link to the changelog's section.
  `scripts/changelog.sh notes` fails without them, so `release-prepare`, `release-check` and the
  release workflow all stop first; RELEASING.md's "Release notes" says how to write them.
