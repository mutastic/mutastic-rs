"""How long mutastic takes, scenario by scenario, for `just bench`:

    bench.py [--slow] [scenario…]      a name picks every scenario it's part of

Each scenario runs the mutastic command MUTASTIC_BIN names on a copy of its own of the pricing
sample, in a temporary directory. `first ms` is on a copy with nothing built; `after ms` is the
median of the runs after it. --slow adds the scenarios that take minutes, on a project of 40
copies of the sample's code and tests. A run that doesn't end as it should fails the benchmark: a
time for something else is worse than none.

The three editions have the same scenarios, by the same names, and this same file; keep them the
same. Python 3.9 or later, the standard library only.
"""

import os
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
# How many times the sample's code is in the --slow scenarios' project.
COPIES = 40
# A scenario runs again until it has both this many runs and this many seconds of them.
FEWEST = 3
SECONDS = 5
# What building and running leave in a project, which a fresh copy hasn't.
LEFT = shutil.ignore_patterns("build", "target", ".build", ".gradle", ".mutastic", "Cargo.lock")


def replaced(text, pairs):
    """`text` with each old word of `pairs` as its new one; every one must be there."""
    for old, new in pairs:
        if old not in text:
            sys.exit(f"bench: the sample no longer has {old!r}, which scripts/bench.py changes")
        text = text.replace(old, new)
    return text


class Java:
    sample = "samples/pricing"
    source = "src/main/java/com/example/pricing/Pricing.java"

    def multiply(self, project):
        """Each copy is a package of its own."""
        test = "src/test/java/com/example/pricing/PricingTest.java"
        for file in (self.source, test):
            text = (project / file).read_text()
            for copy in range(1, COPIES):
                to = project / file.replace("/pricing/", f"/pricing{copy}/")
                to.parent.mkdir()
                pairs = [("package com.example.pricing;", f"package com.example.pricing{copy};")]
                to.write_text(replaced(text, pairs))


class Rust:
    sample = "fixtures/pricing"
    source = "src/lib.rs"

    def multiply(self, project):
        """Each copy is a module of its own, and so are its integration tests, in one binary."""
        library = project / self.source
        text = library.read_text()
        for copy in range(1, COPIES):
            (project / f"src/p{copy}.rs").write_text(text)
        modules = "".join(f"\npub mod p{copy};" for copy in range(1, COPIES))
        library.write_text(text + modules + "\n")
        tests = project / "tests/pricing.rs"
        text = tests.read_text()
        copies = [
            replaced(
                text,
                [
                    ("mod common;", "use super::common;"),
                    ("pricing::Pricing", f"pricing::p{copy}::Pricing"),
                ],
            )
            for copy in range(1, COPIES)
        ]
        modules = [f"\nmod p{copy} {{\n{body}}}\n" for copy, body in enumerate(copies, 1)]
        tests.write_text(text + "".join(modules))


class Swift:
    sample = "samples/pricing"
    source = "Sources/Pricing/Pricing.swift"

    def multiply(self, project):
        """Each copy is a type of its own, its tests in a suite of their own."""
        text = (project / self.source).read_text()
        for copy in range(1, COPIES):
            to = project / f"Sources/Pricing/Pricing{copy}.swift"
            to.write_text(replaced(text, [("struct Pricing", f"struct Pricing{copy}")]))
        text = (project / "Tests/PricingTests/PricingTests.swift").read_text()
        tests = text[text.index("@Test") :]
        for copy in range(1, COPIES):
            body = replaced(tests, [("Pricing(", f"Pricing{copy}(")])
            suite = f"import Pricing\nimport Testing\n\nstruct Suite{copy} {{\n{body}}}\n"
            (project / f"Tests/PricingTests/Pricing{copy}Tests.swift").write_text(suite)


def edition():
    """The edition this checkout is, by its sample's build file."""
    for file, each in (("build.gradle.kts", Java), ("Cargo.toml", Rust), ("Package.swift", Swift)):
        if (ROOT / each.sample / file).is_file():
            return each()
    sys.exit("bench: there's no pricing sample here to run mutastic on")


class Project:
    """A copy of the sample, committed, so --since has a commit to compare with."""

    def __init__(self, where, slow):
        self.edition = edition()
        self.dir = Path(where) / "pricing"
        shutil.copytree(ROOT / self.edition.sample, self.dir, ignore=LEFT)
        if slow:
            self.edition.multiply(self.dir)
        # The sample's own ignore list is the repository's.
        (self.dir / ".gitignore").write_text("build/\ntarget/\n.build/\n.gradle/\n")
        self.git("init", "--quiet")
        self.git("add", "--all")
        who = ["-c", "user.name=bench", "-c", "user.email=bench@localhost"]
        self.git(*who, "-c", "commit.gpgsign=false", "commit", "--quiet", "--message=bench")

    def git(self, *words):
        subprocess.run(["git", *words], cwd=self.dir, check=True)

    def edit(self, turn):
        """Changes one line, to one it hasn't been, that the tests pass with as before."""
        source = self.dir / self.edition.source
        text = source.read_text()
        changed = re.sub(r"total >= \d+", f"total >= {101 + turn}", text, count=1)
        if changed == text:
            sys.exit("bench: the sample no longer has the line scripts/bench.py changes")
        source.write_text(changed)

    def missed(self):
        """The sample's one missed mutant, by its id."""
        said = self.mutastic(["run", "--format=agent"], (0,)).stdout
        found = re.search(r"missed (m[0-9a-f]{8})\b", said)
        if not found:
            sys.exit(f"bench: the sample should have a missed mutant, and has none:\n{said}")
        return found[1]

    def mutastic(self, words, ends):
        """Runs mutastic here; it must exit with one of `ends`."""
        command = [os.environ["MUTASTIC_BIN"], *words]
        ran = subprocess.run(command, cwd=self.dir, capture_output=True, text=True, check=False)
        if ran.returncode not in ends:
            sys.stderr.write(ran.stdout + ran.stderr)
            sys.exit(f"bench: mutastic {' '.join(words)} exited {ran.returncode}, not {ends[0]}")
        return ran


class Scenario:
    """mutastic given `words`, `{id}` being the missed mutant, after an edit when `edits`."""

    def __init__(self, name, words, edits=False, ends=0, slow=False):
        self.name, self.words, self.edits, self.ends, self.slow = name, words, edits, ends, slow

    def time(self):
        """The first run's milliseconds, and the median of those after it."""
        with tempfile.TemporaryDirectory(prefix="mutastic-bench-") as where:
            project = Project(where, self.slow)
            words = self.words
            if "{id}" in words:
                words = [project.missed() if word == "{id}" else word for word in words]
            took = [self.once(project, words, 0)]
            fewest, seconds = (1, 0) if self.slow else (FEWEST, SECONDS)
            while len(took) <= fewest or sum(took[1:]) < seconds * 1000:
                took.append(self.once(project, words, len(took)))
            return took[0], statistics.median(took[1:])

    def once(self, project, words, turn):
        if self.edits:
            project.edit(turn)
        started = time.perf_counter()
        project.mutastic(words, (self.ends,))
        return (time.perf_counter() - started) * 1000


SCENARIOS = [
    Scenario("start", ["--version"]),
    Scenario("mutants", ["mutants"]),
    Scenario("run", ["run"]),
    Scenario("run-edited", ["run"], edits=True),
    Scenario("since", ["run", "--since=HEAD", "--threshold=0"], edits=True),
    Scenario("since-nothing", ["run", "--since=HEAD"]),
    Scenario("explain", ["explain", "{id}"]),
    Scenario("verify", ["verify", "{id}"], ends=1),
    Scenario("run-40", ["run"], slow=True),
    Scenario("since-40", ["run", "--since=HEAD", "--threshold=0"], edits=True, slow=True),
]


def main(words):
    options = [word for word in words if word.startswith("-")]
    names = [word for word in words if not word.startswith("-")]
    for option in options:
        if option != "--slow":
            sys.exit(f"bench: {option} isn't an option: --slow is the only one")
    for name in names:
        if not any(name in scenario.name for scenario in SCENARIOS):
            known = ", ".join(scenario.name for scenario in SCENARIOS)
            sys.exit(f"bench: no scenario is called {name}: {known}")
    if "MUTASTIC_BIN" not in os.environ:
        sys.exit("bench: MUTASTIC_BIN names the mutastic command to time; just bench sets it")
    os.environ["MUTASTIC_BIN"] = str(Path(os.environ["MUTASTIC_BIN"]).resolve())
    print(f"{'scenario':<16} {'first ms':>12} {'after ms':>12}")
    for scenario in SCENARIOS:
        if scenario.slow and not options:
            continue
        if names and not any(name in scenario.name for name in names):
            continue
        first, after = scenario.time()
        print(f"{scenario.name:<16} {first:>12.0f} {after:>12.0f}", flush=True)


if __name__ == "__main__":
    main(sys.argv[1:])
