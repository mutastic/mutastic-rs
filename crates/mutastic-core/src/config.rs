//! `mutastic.yaml`, the nearest at or above the package's directory: the project's own say over
//! which mutants run, in the Java edition's format, read as strictly: a line it doesn't understand
//! is an error that names it, never a guess.
//!
//! ```yaml
//! extends: ../mutastic.yaml
//! rules:
//!   - skip: shop::generated::**
//!     reason: protobuf output
//! plugins:
//!   - rules/strings.yaml
//! operators:
//!   - stronger
//!   - -stream/swap-match
//! gate:
//!   operators:
//!     - stronger
//! doctor:
//!   - skip: untested-code
//!     reason: the importer goes in March
//! ```
//!
//! Patterns name an edition's paths where the Java edition names classes: `**` matches any depth,
//! `*` one name, and a function is its path, `shop::Money::add` in Rust, where Java writes
//! `com.acme.Money#add`. A plugin is a rules file of call operators; an edition without compiled
//! plugins says so of `filters:`, which names a compiled plugin's filters. `gate:`'s `operators:`
//! chooses for `gate open` alone, in place of `operators:`, so an agent's task can be held to more
//! than everyday runs. `doctor:` names checks `mutastic doctor` skips, each with its reason, which
//! it shows.
//!
//! What only an edition knows, it gives through [`Configuring`]: how its paths are written, its
//! arid rules, its operators and their sets, and what `filters:` is told.

use std::path::{Path, PathBuf};

use tastic_output::similar;

use crate::doctor::{Check, Skipped};
use crate::failure::{Code, Failure};

/// What the configuration needs of an edition.
pub trait Configuring {
    /// What's between the names of a path, as a rule's pattern writes it: `::`.
    const SEPARATOR: &'static str;
    /// What a path written from the top of the project starts with: `crate`.
    const ROOT: &'static str;
    /// Why `filters:` is an error, after the filter's name: `filters come from compiled plugins,
    /// which the Rust edition doesn't have yet`.
    const NO_FILTERS: &'static str;

    /// The id of the arid rule a skip's reason is of, `mutastic:output`.
    fn arid_rule(reason: &str) -> Option<&'static str>;
    /// Every arid rule's id, in order.
    fn arid_ids() -> Vec<&'static str>;
    /// The operators a set chooses, by id, its rules files' among them: `defaults`, `stronger`,
    /// `extended` or `all`.
    fn set(name: &str) -> Vec<&'static str>;
    /// Every operator, by id, its rules files' among them.
    fn operators() -> Vec<&'static str>;

    /// Every name that leaves out `test`, as a run shows it, for `--exclude-tests` and
    /// `exclude-tests:` (decision 28): the test, and each module above it, `pricing::tests` for
    /// `pricing::tests::big_orders`, as a class named to the Java edition leaves out its methods.
    /// An edition whose tests are named otherwise gives its own.
    fn test_names(test: &str) -> Vec<String> {
        let mut names = vec![test.to_string()];
        let mut module = test;
        while let Some((above, _)) = module.rsplit_once(Self::SEPARATOR) {
            names.push(above.to_string());
            module = above;
        }
        names
    }
}

/// The project's configuration file, in its directory.
pub const FILE: &str = "mutastic.yaml";

/// A project's decision: skip the mutants in some code, mutate code a filter would skip, or name
/// calls of its own that only write output.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rule {
    /// Whether it's a `mutate:` rule.
    pub mutate: bool,
    /// An `output:` rule: calls of the functions or macros `target` names only write output, as
    /// a logger's do, and are skipped as `mutastic:output` with the rule's reason.
    pub output: bool,
    /// The pattern the rule names: `shop::generated::**`.
    pub target: String,
    /// Why, as `reason:` gives it.
    pub reason: String,
    /// A `mutate:` rule's `arid:` list: the ids of the arid rules it brings back
    /// (`mutastic:output`); empty for every arid skip, and for a `skip:` rule.
    pub arid: Vec<String>,
}

impl Rule {
    /// Whether the rule covers the function at `path` (`shop::Money::add`), or the item holding it
    /// (`shop::Money`), as a Java rule covers a method or its class.
    pub fn covers<E: Configuring>(&self, path: &str) -> bool {
        glob::<E>(&self.target, path)
            || path
                .rsplit_once(E::SEPARATOR)
                .is_some_and(|(holder, _)| glob::<E>(&self.target, holder))
    }

    /// `skip: shop::generated::**`, as the rule was written.
    pub fn written(&self) -> String {
        format!("{}: {}", verb(self.mutate, self.output), self.target)
    }

    /// Whether it's a `skip:` rule.
    pub fn skips(&self) -> bool {
        !self.mutate && !self.output
    }

    /// Whether an `output:` rule names the function or macro a statement calls, by its path as
    /// written (`audit::record`, `counter`): the path's segments are the last of the rule's, each
    /// matched as a name in it is, or the whole path matches it.
    pub fn names_call<E: Configuring>(&self, path: &str) -> bool {
        if !self.output || path.is_empty() {
            return false;
        }
        let whole = format!("{}{}{path}", E::ROOT, E::SEPARATOR);
        if glob::<E>(&self.target, path) || glob::<E>(&self.target, &whole) {
            return true;
        }
        let target: Vec<&str> = self.target.split(E::SEPARATOR).collect();
        let called: Vec<&str> = path.split(E::SEPARATOR).collect();
        called.len() <= target.len()
            && !self.target.contains("**")
            && target[target.len() - called.len()..]
                .iter()
                .zip(&called)
                .all(|(pattern, name)| glob::<E>(pattern, name))
    }

    /// `arid: only calls audit::record (the audit trail)`: the skip of a call an `output:` rule
    /// names.
    pub fn output_reason(&self, path: &str) -> String {
        format!("arid: only calls {path} ({})", self.reason)
    }

    /// Whether a `mutate:` rule brings back a mutant skipped for `reason` (`arid: only writes
    /// output`): an arid skip, of one of the rules its `arid:` lists if it has one.
    pub fn brings_back<E: Configuring>(&self, reason: &str) -> bool {
        // An `output:` rule's skips are arid, and a `mutate:` rule brings them back.
        self.mutate
            && reason.starts_with("arid:")
            && (self.arid.is_empty()
                || E::arid_rule(reason).is_some_and(|rule| self.arid.iter().any(|id| id == rule)))
    }

    /// `user: protobuf output (rule `skip: shop::generated::**`)`: the skip reason a mutant gets.
    pub fn skip_reason(&self) -> String {
        format!("user: {} (rule `{}`)", self.reason, self.written())
    }
}

/// What a rule starts with: `skip`, `mutate` or `output`.
fn verb(mutate: bool, output: bool) -> &'static str {
    match (mutate, output) {
        (true, _) => "mutate",
        (false, true) => "output",
        (false, false) => "skip",
    }
}

/// `**` matches across the edition's separator, `*` within one name.
fn glob<E: Configuring>(pattern: &str, text: &str) -> bool {
    fn matches(pattern: &[u8], text: &[u8], stop: u8) -> bool {
        match pattern {
            [] => text.is_empty(),
            [b'*', b'*', rest @ ..] => (0..=text.len()).any(|at| matches(rest, &text[at..], stop)),
            [b'*', rest @ ..] => (0..=text.len())
                .take_while(|&at| at == 0 || text[at - 1] != stop)
                .any(|at| matches(rest, &text[at..], stop)),
            [first, rest @ ..] => text.first() == Some(first) && matches(rest, &text[1..], stop),
        }
    }
    let stop = E::SEPARATOR.as_bytes().first().copied().unwrap_or(b':');
    matches(pattern.as_bytes(), text.as_bytes(), stop)
}

/// What a project's `mutastic.yaml` says, with what any file it `extends:` says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Configuration {
    /// `rules:`: the file's own first, then those of a file it extends.
    pub rules: Vec<Rule>,
    /// Rules files, each found from the file that names it: once read, the path from where the
    /// first file was read.
    pub plugins: Vec<PathBuf>,
    /// Where each of `plugins` is named, `mutastic.yaml line 4`, for an error about it.
    pub plugins_from: Vec<String>,
    /// `operators:`, each entry as written: empty when it chooses none.
    pub operators: Vec<String>,
    /// Where each of `operators` is written, `mutastic.yaml line 4`, for an error about it.
    pub operators_from: Vec<String>,
    /// The operators `gate:` chooses for a gated task: empty when it chooses none, and the gate
    /// runs `operators`.
    pub gate_operators: Vec<String>,
    /// Where each of `gate_operators` is written.
    pub gate_operators_from: Vec<String>,
    /// The tests `exclude-tests:` leaves out of every run, each with its reason.
    pub exclude_tests: Vec<ExcludedTest>,
    /// `timeout-ceiling:`, the most one mutant's tests may take in all: none when the file sets
    /// none, and the suite's own time sets it.
    pub timeout_ceiling: Option<std::time::Duration>,
    /// `build:`'s `args:`, what the build tool gets on each build call, each with where it's written: none
    /// when the file has none.
    pub build_args: Option<Vec<(String, String)>>,
    /// The checks `doctor:` has `mutastic doctor` skip, each with its reason.
    pub skipped_checks: Vec<Skipped>,
}

pub use crate::run::ExcludedTest;

/// Two entries for one test are one: the first file to name it gives the reason.
fn joined_tests(first: Vec<ExcludedTest>, then: Vec<ExcludedTest>) -> Vec<ExcludedTest> {
    let mut both = first;
    for each in then {
        if !both.iter().any(|kept| kept.test == each.test) {
            both.push(each);
        }
    }
    both
}

/// Two entries for one check are one, likewise.
fn joined_checks(first: Vec<Skipped>, then: Vec<Skipped>) -> Vec<Skipped> {
    let mut both: Vec<Skipped> = Vec::new();
    for each in first.into_iter().chain(then) {
        if !both.iter().any(|kept| kept.check == each.check) {
            both.push(each);
        }
    }
    both
}

impl Configuration {
    /// The configuration in `dir`, or none when it has no `mutastic.yaml`: the file's own, then
    /// what it `extends:`, in turn. A file adds another's only when it says so, so one file and the
    /// ones it names are all that apply, never a cascade nobody wrote down.
    pub fn read<E: Configuring>(dir: &Path) -> Result<Configuration, Failure> {
        Self::read_chain::<E>(dir).map_err(|error| Code::Config.with(error))
    }

    fn read_chain<E: Configuring>(dir: &Path) -> Result<Configuration, String> {
        let base = normalized(dir);
        let first = base.join(FILE);
        if !first.is_file() {
            return Ok(Configuration::default());
        }
        // Named with `/` on every platform, as the file's own `extends:` lines name them.
        let shown = |file: &Path| {
            let names: Vec<String> = relative(&base, file)
                .components()
                .map(|name| name.as_os_str().to_string_lossy().into_owned())
                .collect();
            names.join("/")
        };
        // The files read so far, in order, so one that comes back round is an error, not a loop.
        let mut chain = vec![first.clone()];
        let mut file = first;
        let mut config = Configuration::default();
        loop {
            let text = std::fs::read_to_string(&file)
                .map_err(|error| format!("{}: {error}", shown(&file)))?;
            let written = parse_as::<E>(&text, &shown(&file))?;
            let from = file.parent().map(Path::to_path_buf).unwrap_or_default();
            config = config.over(written.own.found_from(&from));
            let Some(extends) = written.extends else {
                return Ok(config);
            };
            let named = normalized(&from.join(&extends.path));
            if !named.is_file() {
                return Err(format!(
                    "{} line {}: extends {}, which isn't there",
                    shown(&file),
                    extends.line,
                    extends.path
                ));
            }
            if chain.contains(&named) {
                let names: Vec<String> = chain.iter().chain([&named]).map(|f| shown(f)).collect();
                return Err(format!(
                    "extends: goes round in a loop: {}",
                    names.join(" extends ")
                ));
            }
            chain.push(named.clone());
            file = named;
        }
    }

    /// This file's say over `parent`'s: its rules first, so a package's own reason is the one
    /// shown, then the parent's; the plugins of both; and its operators, and its gate's, if it
    /// chooses any, in place of the parent's, as `--operators` replaces them.
    fn over(self, parent: Configuration) -> Configuration {
        let named = |plugins: Vec<PathBuf>, from: Vec<String>| -> Vec<Named> {
            plugins
                .into_iter()
                .zip(from)
                .map(|(p, f)| Named(p, f))
                .collect()
        };
        let plugins = joined(
            named(self.plugins, self.plugins_from),
            named(parent.plugins, parent.plugins_from),
        );
        let (plugins, plugins_from) = plugins.into_iter().map(|Named(p, f)| (p, f)).unzip();
        Configuration {
            rules: joined(self.rules, parent.rules),
            exclude_tests: joined_tests(self.exclude_tests, parent.exclude_tests),
            skipped_checks: joined_checks(self.skipped_checks, parent.skipped_checks),
            plugins,
            plugins_from,
            operators_from: if self.operators.is_empty() {
                parent.operators_from
            } else {
                self.operators_from
            },
            operators: if self.operators.is_empty() {
                parent.operators
            } else {
                self.operators
            },
            gate_operators_from: if self.gate_operators.is_empty() {
                parent.gate_operators_from
            } else {
                self.gate_operators_from
            },
            gate_operators: if self.gate_operators.is_empty() {
                parent.gate_operators
            } else {
                self.gate_operators
            },
            timeout_ceiling: self.timeout_ceiling.or(parent.timeout_ceiling),
            build_args: self.build_args.or(parent.build_args),
        }
    }

    /// The same configuration, its plugins found from `dir`, the directory of the file that
    /// names them.
    fn found_from(self, dir: &Path) -> Configuration {
        let plugins = self
            .plugins
            .iter()
            .map(|plugin| normalized(&dir.join(plugin)))
            .collect();
        Configuration { plugins, ..self }
    }
}

/// `first` then `then`, each once.
fn joined<T: PartialEq>(first: Vec<T>, then: Vec<T>) -> Vec<T> {
    let mut both = first;
    for each in then {
        if !both.contains(&each) {
            both.push(each);
        }
    }
    both
}

/// A plugin, and where it's named.
struct Named(PathBuf, String);

/// A plugin named twice, by two files, is one plugin: the first file to name it says where.
impl PartialEq for Named {
    fn eq(&self, other: &Named) -> bool {
        self.0 == other.0
    }
}

/// Where a package's `mutastic.yaml` is: the nearest at or above the package's directory, no
/// higher than the top of its git repository, or, outside one, than the directory the run is on,
/// so a stray file above the project is never read. Both are absolute. The same package gets the
/// same rules from the workspace's top as from its own directory.
pub fn nearest(package: &Path, run: &Path) -> Option<PathBuf> {
    let top = package
        .ancestors()
        .find(|at| at.join(".git").exists())
        .unwrap_or(run);
    package
        .ancestors()
        .take_while(|at| at.starts_with(top))
        .find(|at| at.join(FILE).is_file())
        .map(Path::to_path_buf)
}

/// The path without `.` and with each `..` taking away the name before it, as Java's `normalize`
/// does: a file named two ways is one file.
pub fn normalized(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir
                if matches!(out.components().next_back(), Some(Component::Normal(_))) =>
            {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// The path to `to` from the directory `from`, both normalized: `../mutastic.yaml`.
pub fn relative(from: &Path, to: &Path) -> PathBuf {
    let from: Vec<_> = from.components().collect();
    let to: Vec<_> = to.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut path: PathBuf = from[shared..].iter().map(|_| "..").collect();
    path.extend(&to[shared..]);
    path
}

/// One file as written: its own say, and the file it `extends:`, if any.
struct Written {
    own: Configuration,
    extends: Option<Extends>,
}

/// `extends: <path>`, on its line.
struct Extends {
    line: usize,
    path: String,
}

/// Reads the file a line at a time, in the shape above, as `mutastic.yaml` in the directory it's
/// read from.
pub fn parse<E: Configuring>(text: &str) -> Result<Configuration, String> {
    parse_as::<E>(text, FILE).map(|written| written.own)
}

/// Reads a file that its errors name as `shown`.
fn parse_as<E: Configuring>(text: &str, shown: &str) -> Result<Written, String> {
    let mut config = Configuration::default();
    let mut extends: Option<Extends> = None;
    let mut section = "";
    // Under `gate:`, whether its `operators:` has been read.
    let mut gate_key = false;
    let mut pending: Option<Pending> = None;
    // The test under `exclude-tests:` being read, and its reason once read.
    let mut pending_test: Option<(String, Option<String>)> = None;
    // The check under `doctor:` being read, until its reason.
    let mut pending_check: Option<String> = None;
    let mut last = 0;
    for (index, folded_line) in folded(text, shown)? {
        let error = |what: &str| format!("{shown} line {}: {what}", index + 1);
        let line = folded_line.as_str();
        if line.trim().is_empty() {
            continue;
        }
        last = index + 1;
        if !line.starts_with(' ') {
            if let Some(rule) = pending.take() {
                config.rules.push(rule.done().map_err(|what| error(&what))?);
            }
            if let Some(test) = pending_test.take() {
                config
                    .exclude_tests
                    .push(test_done(test).map_err(|what| error(&what))?);
            }
            if let Some(check) = &pending_check {
                return Err(error(&needs_reason(check)));
            }
            if let Some(path) = line.trim().strip_prefix("extends:") {
                if extends.is_some() {
                    return Err(error("a file extends one other file, once"));
                }
                let path = value(path);
                if path.is_empty() {
                    return Err(error("`extends:` needs a path, such as ../mutastic.yaml"));
                }
                extends = Some(Extends {
                    line: index + 1,
                    path,
                });
                section = "";
                continue;
            }
            if let Some(ceiling) = line.trim().strip_prefix("timeout-ceiling:") {
                if config.timeout_ceiling.is_some() {
                    return Err(error("a file sets `timeout-ceiling:` once"));
                }
                let ceiling = parse_ceiling(&value(ceiling));
                config.timeout_ceiling = Some(ceiling.map_err(|what| error(&what))?);
                section = "";
                continue;
            }
            section = match line.trim() {
                "rules:" => "rules",
                "plugins:" => "plugins",
                "filters:" => "filters",
                "operators:" => "operators",
                "exclude-tests:" => "exclude-tests",
                "gate:" => "gate",
                "build:" => "build",
                "doctor:" => "doctor",
                key if key.starts_with("build:") => return Err(error(BUILD_SHAPE)),
                key if key.starts_with("gate:") => return Err(error(GATE_SHAPE)),
                line => return Err(error(&not_a_section(line))),
            };
            continue;
        }
        let item = line.trim();
        if section == "build" {
            match (item, config.build_args.as_mut()) {
                ("args:", None) => config.build_args = Some(Vec::new()),
                ("args:", Some(_)) => return Err(error("build: has args: once")),
                (item, Some(args)) => {
                    let word = listed(item).ok_or_else(|| error(BUILD_SHAPE))?;
                    args.push((word, format!("{shown} line {}", index + 1)));
                }
                _ => return Err(error(BUILD_SHAPE)),
            }
            continue;
        }
        if section == "rules" {
            let indent = line.len() - line.trim_start().len();
            if let Some(rule) = pending.as_mut() {
                if rule.arid_indent.is_some_and(|under| indent > under) && item.starts_with("- ") {
                    rule.arid_id::<E>(&value(&item[2..]))
                        .map_err(|what| error(&what))?;
                    continue;
                }
                rule.arid_indent = None;
                if let Some(reason) = item.strip_prefix("reason:") {
                    if rule.reason.is_some() {
                        return Err(error(&format!(
                            "the rule `{}` has one `reason:`",
                            rule.written()
                        )));
                    }
                    rule.reason = Some(value(reason));
                    continue;
                }
                if let Some(arid) = item.strip_prefix("arid:") {
                    rule.arid::<E>(&value(arid), indent)
                        .map_err(|what| error(&what))?;
                    continue;
                }
            }
            let listed = listed(item).ok_or_else(|| error("expected a list item, `- …`"))?;
            let (verb, target) = listed.split_once(':').unwrap_or(("", ""));
            if verb != "skip" && verb != "mutate" && verb != "output" {
                if let Some(rule) = similar::closest(verb, ["skip", "mutate", "output"]) {
                    return Err(error(&format!(
                        "{verb}: isn't a rule. There's one called {rule}:."
                    )));
                }
                return Err(error(
                    "a rule is `- skip: <pattern>`, `- mutate: <pattern>` or `- output: <pattern>`, then `reason: …`",
                ));
            }
            if let Some(rule) = pending.take() {
                config.rules.push(rule.done().map_err(|what| error(&what))?);
            }
            pending = Some(Pending {
                mutate: verb == "mutate",
                output: verb == "output",
                target: value(target),
                ..Pending::default()
            });
            continue;
        }
        if section == "exclude-tests" {
            if let Some((test, reason)) = pending_test.as_mut() {
                if let Some(why) = item.strip_prefix("reason:") {
                    if reason.is_some() {
                        return Err(error(&format!("the test `{test}` has one `reason:`")));
                    }
                    *reason = Some(value(why));
                    continue;
                }
            }
            let test = listed(item)
                .and_then(|listed| listed.strip_prefix("test:").map(value))
                .filter(|test| !test.is_empty())
                .ok_or_else(|| error(TEST_SHAPE))?;
            if let Some(done) = pending_test.take() {
                config
                    .exclude_tests
                    .push(test_done(done).map_err(|what| error(&what))?);
            }
            pending_test = Some((test, None));
            continue;
        }
        if section == "doctor" {
            let reason = item.strip_prefix("reason:").map(value);
            let reason = reason.filter(|reason| !reason.is_empty());
            match (pending_check.take(), reason) {
                (Some(check), Some(reason)) => {
                    config.skipped_checks.push(Skipped { check, reason });
                }
                (Some(check), None) => return Err(error(&needs_reason(&check))),
                (None, _) => pending_check = Some(check_named(item).map_err(|what| error(&what))?),
            }
            continue;
        }
        if section == "gate" {
            if item == "operators:" && !gate_key {
                gate_key = true;
                continue;
            }
            let listed = listed(item)
                .filter(|_| gate_key)
                .ok_or_else(|| error(GATE_SHAPE))?;
            config.gate_operators.push(listed);
            config
                .gate_operators_from
                .push(format!("{shown} line {}", index + 1));
            continue;
        }
        let listed = listed(item).ok_or_else(|| error("expected a list item, `- …`"))?;
        match section {
            "plugins" => {
                config.plugins.push(PathBuf::from(listed));
                config
                    .plugins_from
                    .push(format!("{shown} line {}", index + 1));
            }
            "operators" => {
                config.operators.push(listed);
                config
                    .operators_from
                    .push(format!("{shown} line {}", index + 1));
            }
            "filters" => return Err(error(&format!("the filter {listed}: {}", E::NO_FILTERS))),
            _ => return Err(error("a list item needs a section above it")),
        }
    }
    if let Some(rule) = pending.take() {
        config.rules.push(
            rule.done()
                .map_err(|what| format!("{shown} line {last}: {what}"))?,
        );
    }
    if let Some(test) = pending_test.take() {
        config
            .exclude_tests
            .push(test_done(test).map_err(|what| format!("{shown} line {last}: {what}"))?);
    }
    if let Some(check) = &pending_check {
        return Err(format!("{shown} line {last}: {}", needs_reason(check)));
    }
    config.skipped_checks = joined_checks(std::mem::take(&mut config.skipped_checks), Vec::new());
    Ok(Written {
        own: config,
        extends,
    })
}

/// The check that `- skip: <check>` under `doctor:` names.
fn check_named(item: &str) -> Result<String, String> {
    let check = listed(item)
        .and_then(|listed| listed.strip_prefix("skip:").map(value))
        .filter(|check| !check.is_empty())
        .ok_or("a check doctor skips is `- skip: <check>`, then `reason: …`")?;
    let checks: Vec<String> = Check::skippable().map(String::from).collect();
    if checks.contains(&check) {
        return Ok(check);
    }
    Err(
        match similar::closest(&check, checks.iter().map(String::as_str)) {
            Some(close) => format!("{check} isn't a check. There's one called {close}."),
            None => format!(
                "{check} isn't a check doctor can skip; they are {}",
                crate::at::listed(&checks, "and")
            ),
        },
    )
}

/// What a skipped check without its reason is told: what's skipped is always said, with why.
fn needs_reason(check: &str) -> String {
    format!("the check `{check}` needs a `reason:` under it: why it's skipped, which doctor shows")
}

/// What an entry under `exclude-tests:` is, as an error says it.
const TEST_SHAPE: &str = "a test to leave out is `- test: <name>`, then `reason: …`";

/// A test to leave out, once it has its reason: a test left out says why, in the summary, so one
/// without a reason is an error.
fn test_done((test, reason): (String, Option<String>)) -> Result<ExcludedTest, String> {
    match reason.filter(|reason| !reason.is_empty()) {
        Some(reason) => Ok(ExcludedTest { test, reason }),
        None => Err(format!(
            "the test `{test}` needs a `reason:` under it: why it's left out, which the summary \
             shows"
        )),
    }
}

/// A rule being read: its verb and pattern, and what's under it so far.
#[derive(Default)]
struct Pending {
    mutate: bool,
    output: bool,
    target: String,
    reason: Option<String>,
    arid: Vec<String>,
    arid_given: bool,
    /// The indent of an `arid:` with its list under it, while that list is read.
    arid_indent: Option<usize>,
}

impl Pending {
    fn written(&self) -> String {
        format!("{}: {}", verb(self.mutate, self.output), self.target)
    }

    /// A `mutate:` rule's `arid:`: a list on its line, `[mutastic:output]`, one id, or nothing,
    /// and its list on the lines under it.
    fn arid<E: Configuring>(&mut self, value: &str, indent: usize) -> Result<(), String> {
        if !self.mutate {
            return Err(format!(
                "`arid:` goes on a `mutate:` rule: it says which arid skips to bring back, and {}",
                if self.output {
                    "an `output:` rule's calls are all skipped as `mutastic:output`"
                } else {
                    "a `skip:` rule skips everything it covers"
                }
            ));
        }
        if self.arid_given {
            return Err(format!(
                "the rule `{}` has one `arid:` list",
                self.written()
            ));
        }
        self.arid_given = true;
        if value.is_empty() {
            self.arid_indent = Some(indent);
            return Ok(());
        }
        let items = value
            .strip_prefix('[')
            .and_then(|inner| inner.strip_suffix(']'))
            .unwrap_or(value);
        if items.trim().is_empty() {
            return Ok(());
        }
        for id in items.split(',') {
            self.arid_id::<E>(&self::value(id))?;
        }
        Ok(())
    }

    /// One id in an `arid:` list, which must be one of mutastic's arid rules.
    fn arid_id<E: Configuring>(&mut self, id: &str) -> Result<(), String> {
        let ids = E::arid_ids();
        if !ids.contains(&id) {
            return Err(match similar::closest(id, ids.iter().copied()) {
                Some(close) => format!("{id} isn't an arid rule. There's one called {close}."),
                None => format!(
                    "{} isn't an arid rule; the rules are {}",
                    if id.is_empty() { "\"\"" } else { id },
                    match ids.split_last() {
                        Some((last, rest)) if !rest.is_empty() =>
                            format!("{} and {last}", rest.join(", ")),
                        _ => ids.join(""),
                    }
                ),
            });
        }
        self.arid.push(id.to_string());
        Ok(())
    }

    /// The rule, once it has its reason: every skip says why, so a rule without one is an error,
    /// not "no reason given".
    fn done(self) -> Result<Rule, String> {
        let written = self.written();
        let Some(reason) = self.reason else {
            return Err(format!("the rule `{written}` needs a `reason:` under it"));
        };
        if self.arid_given && self.arid.is_empty() {
            return Err(format!(
                "the rule `{written}` has an empty `arid:` list: name the rules to bring back, or \
                 leave `arid:` out to bring back every arid skip"
            ));
        }
        Ok(Rule {
            mutate: self.mutate,
            output: self.output,
            target: self.target,
            reason,
            arid: self.arid,
        })
    }
}

fn listed(item: &str) -> Option<String> {
    item.strip_prefix("- ").map(value)
}

/// A value, without the quotes around it.
pub fn value(text: &str) -> String {
    let value = text.trim();
    let quoted = value.len() >= 2
        && ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')));
    if quoted {
        value[1..value.len() - 1].to_string()
    } else {
        value.to_string()
    }
}

/// A `#` at the start or after a space starts a comment, as in YAML.
/// The file's lines, comments gone, each by its index from 0, with a folded value on its key's
/// line: `reason: >-` and the lines under it, further in, read as one, as YAML folds them. A
/// literal `|`, whose lines a one-line value can't keep, is refused. As the Java edition reads it.
fn folded(text: &str, shown: &str) -> Result<Vec<(usize, String)>, String> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while at < lines.len() {
        let index = at;
        let line = without_comment(lines[at]).trim_end();
        let indent = line.len() - line.trim_start().len();
        // `key: >-`, the marker after a space, as YAML has it: `see foo:>` is a plain value
        let style = line
            .rsplit_once(':')
            .filter(|(_, rest)| rest.starts_with([' ', '\t']))
            .map(|(key, rest)| (key, rest.trim()));
        match style {
            Some((key, ">" | ">-" | ">+")) => {
                let mut value = String::new();
                while at + 1 < lines.len() && continues(lines[at + 1], indent) {
                    at += 1;
                    let more = without_comment(lines[at]).trim();
                    if !value.is_empty() && !more.is_empty() {
                        value.push(' ');
                    }
                    value.push_str(more);
                }
                out.push((index, format!("{key}: {value}")));
            }
            Some((_, "|" | "|-" | "|+")) => {
                return Err(format!(
                    "{shown} line {}: a value is one line: fold a long one with `>-` and the lines under it",
                    index + 1
                ));
            }
            _ => out.push((index, line.to_string())),
        }
        at += 1;
    }
    Ok(out)
}

/// Whether `raw` is a line of a folded value whose key is `indent` in: blank, or further in.
fn continues(raw: &str, indent: usize) -> bool {
    raw.trim().is_empty() || raw.len() - raw.trim_start().len() > indent
}

/// `line` without its `#` comment: one at the start, or after a space.
pub fn without_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    for at in 0..bytes.len() {
        if bytes[at] == b'#' && (at == 0 || bytes[at - 1] == b' ') {
            return &line[..at];
        }
    }
    line
}

/// The operators `entries` choose, as `--operators` and `operators:` read them: a set
/// (`defaults`, `stronger`, `extended`, `all`), a namespace (`stream`) or an operator's id, each
/// adding to the ones before, or after `-` taking away; a rules file's operators count too.
pub fn resolve<E: Configuring>(
    entries: &[String],
    from: &str,
) -> Result<Vec<&'static str>, Failure> {
    let from = vec![from.to_string(); entries.len()];
    resolve_from::<E>(entries, &from)
}

/// The operators `entries` choose, each said, in an error, to be from its own place in `from`.
pub fn resolve_from<E: Configuring>(
    entries: &[String],
    from: &[String],
) -> Result<Vec<&'static str>, Failure> {
    let mut chosen: Vec<&'static str> = Vec::new();
    // A list that only leaves operators out leaves them out of the defaults: `-stream`.
    if entries.iter().all(|entry| entry.starts_with('-')) {
        chosen.extend(E::set("defaults"));
    }
    for (index, entry) in entries.iter().enumerate() {
        let (remove, name) = match entry.strip_prefix('-') {
            Some(name) => (true, name),
            None => (false, entry.as_str()),
        };
        let matched: Vec<&'static str> = match name {
            "defaults" | "stronger" | "extended" | "all" => E::set(name),
            _ => E::operators()
                .into_iter()
                .filter(|id| {
                    *id == name || (!name.contains('/') && id.starts_with(&format!("{name}/")))
                })
                .collect(),
        };
        if matched.is_empty() {
            let from = from.get(index).map_or("", String::as_str);
            return Err(Code::Config.with(no_operator::<E>(from, name)));
        }
        if remove {
            chosen.retain(|id| !matched.contains(id));
        } else {
            for id in matched {
                if !chosen.contains(&id) {
                    chosen.push(id);
                }
            }
        }
    }
    Ok(chosen)
}

/// What a line at the left that isn't a section is told, as the Java edition tells it: a list on
/// the section's own line, which goes a line under it; a close name; or the sections there are.
fn not_a_section(line: &str) -> String {
    let key = line.find(':').map_or(line, |colon| &line[..=colon]);
    let bare = key.trim_end_matches(':');
    if SECTIONS.contains(&bare) {
        let item = line[key.len()..]
            .trim()
            .trim_start_matches('[')
            .trim_end_matches(']');
        return format!("{key} takes a list, an item a line under it:\n  {key}\n    - {item}");
    }
    match similar::closest(bare, SECTIONS.iter().copied()) {
        Some(close) => format!("{key} isn't a section. There's one called {close}:."),
        None => format!(
            "{key} isn't a section; the sections are extends:, rules:, plugins:, filters:, \
             operators:, exclude-tests:, gate:, build:, timeout-ceiling: and doctor:"
        ),
    }
}

/// The sections a `mutastic.yaml` has, without their colons.
const SECTIONS: &[&str] = &[
    "extends",
    "rules",
    "plugins",
    "filters",
    "operators",
    "exclude-tests",
    "gate",
    "build",
    "timeout-ceiling",
    "doctor",
];

/// What `build:` takes, as an error says it.
pub const BUILD_SHAPE: &str =
    "build: takes args:, a list under it:\n  build:\n    args:\n      - --offline";

/// What `gate:` takes, as an error says it.
const GATE_SHAPE: &str =
    "gate: takes operators:, a list under it:\n  gate:\n    operators:\n      - stronger";

/// `name` is no set, namespace or operator mutastic has: what `--operators` and `operators:` take,
/// and a close name.
fn no_operator<E: Configuring>(from: &str, name: &str) -> String {
    let ids: Vec<&str> = E::operators();
    let mut namespaces: Vec<&str> = ids
        .iter()
        .filter_map(|id| id.split_once('/').map(|(space, _)| space))
        .collect();
    namespaces.sort_unstable();
    namespaces.dedup();
    let sets = ["defaults", "stronger", "extended", "all"];
    let names = sets.iter().chain(&namespaces).chain(&ids).copied();
    format!(
        "{from}: {name} isn't an operator mutastic has.{}\n\
         It takes a set ({}), a namespace ({}) or an operator's id. To see each id:\n  \
         mutastic mutants --operators=all",
        similar::offered(name, names),
        listed_or(&sets),
        listed_or(&namespaces),
    )
}

/// `a, b or c`.
fn listed_or(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [only] => only.to_string(),
        [rest @ .., last] => format!("{} or {last}", rest.join(", ")),
    }
}

/// `timeout-ceiling:`'s value, a whole number with its unit: `90s`, `10m` or `2h`.
pub fn parse_ceiling(text: &str) -> Result<std::time::Duration, String> {
    let unit = |suffix: char, seconds: u64| {
        text.strip_suffix(suffix)
            .filter(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|number| number.parse::<u64>().ok())
            .and_then(|number| number.checked_mul(seconds))
    };
    match unit('s', 1).or_else(|| unit('m', 60)).or_else(|| unit('h', 3600)) {
        Some(seconds) if seconds > 0 => Ok(std::time::Duration::from_secs(seconds)),
        _ => Err(format!(
            "`timeout-ceiling:` takes a time above 0 with its unit, such as 10m, 90s or 2h, not {text}"
        )),
    }
}
