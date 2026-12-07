# The contract's pins

`tests/e2e/contract.rs` holds this edition to the editions' contract, which lives in the Java
repository. [`source.json`](source.json) says where: the repository and the file in it. The commit
the check reads it at is the newest pin in [`pins/`](pins), the one furthest along that
repository's main.

When the commit was one line of one file, every pull request that moved it changed that line, so
any two open together conflicted, and each merge sent the rest back to be pinned again. So each
pin is a file of its own, and the check reads the newest.

## Adding a pin

A pull request that needs a later contract (an option added, a difference recorded or closed)
adds a file `contract/pins/<slug>.json`, the slug a few words of your own in lower case with
hyphens:

```sh
scripts/pin-contract.sh take-operators-as-java            # mutastic main, as it is now
scripts/pin-contract.sh take-operators-as-java 1f83d4d    # a commit, or a branch
```

```json
{
  "commit": "21a50a9347b6313ab9e7777de0fb0a232b676729",
  "date": "2026-11-22T10:03:40Z",
  "position": 16
}
```

`commit` is the Java repository's commit, in full. `position` is where it sits on that repository's
main: the count of commits since the anchor [`source.json`](source.json) names, and what orders the
pins, so the newest is the one furthest along. `date` is the commit's committer date in UTC, for
reading, and to tell apart two pins at one position, as a pull request's head and a commit of main
can be. A date can't order them by itself: the merge queue has landed commits on main with dates
out of order. Never edit another pull request's pin, and leave the older ones where they are: the
newest wins, so they do nothing.

## What the newest pin means for an open pull request

The merge queue runs a pull request merged with main, so against the newest pin of the two. A
pull request with an older pin is then checked against a later contract than it was written for,
which is right when its commit is on mutastic main: main only moves forward.

A pin to a mutastic pull request's head, not yet merged, holds only while it is the newest. Once
that pull request merges, move the pin to its merge commit, by running the script again with the
same slug. That changes your own file and no one else's.

## The shared tooling

The pin logic isn't this repository's own: `scripts/pin-contract.sh` fetches the contract's
tooling, `docs/scripts/contract.mjs` in the Java repository (`tool` in
[`source.json`](source.json)), from its main and runs it here, so every edition pins the same way.
It needs node. The newest pin is read in `tests/contract/reading.rs`, as the check runs inside
`cargo test`.

## What this edition claims

The contract states each behaviour once. This edition follows every shared entry, fills each slot
(a difference with `each`) with its binding's `says`, and keeps only the deviations that name
`rust` and don't mark it `implemented`: one it has carried out is gone for it, while the entry
waits for the other editions it names, so its items are checked as the shared text says. One that
is `pending` has an issue and a target release, and `scripts/release-check.sh`
refuses a release while any such entry has no issue or target, or a target gone by, or a `dated`
one has reached its `until`: the shared `contract.mjs release rust X.Y.Z`, on the contract at the
pin.

## At a release

The pins older than the newest can go: `scripts/pin-contract.sh prune` deletes them.
