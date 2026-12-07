//! Which functions each call can reach, and for every function the shortest way from it to
//! something a unit test may not do.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::facts::Call;
use super::index::{Function, Unit};
use super::workspace::{Kind, Package};

/// A call from one function to another, and the line it's on.
#[derive(Debug, Clone, Copy)]
pub struct Edge {
    pub to: usize,
    pub line: usize,
}

/// How many times a method call's receiver is looked for in what the calls before it return.
const ROUNDS: usize = 4;

/// The functions each one may call, by name: a call is taken to reach every function of the
/// crates it can see that it could name, so a test is never let off for a call it could make.
pub fn edges(packages: &[Package], units: &[Unit], functions: &[Function]) -> Vec<Vec<Edge>> {
    let mut by_name: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (index, function) in functions.iter().enumerate() {
        by_name
            .entry(function.name.as_str())
            .or_default()
            .push(index);
    }
    let read = Read {
        packages,
        units,
        functions,
        by_name,
    };
    let mut mentions: Vec<BTreeSet<String>> = functions
        .iter()
        .map(|function| function.mentions.clone())
        .collect();
    let mut edges = read.edges(&mentions);
    // A method of what a call returns: `for_all(…).check(…)` names no type, but `for_all` returns
    // a `ForAll`, whose `check` it is.
    for _ in 0..ROUNDS {
        let mut grown = false;
        for (caller, outgoing) in edges.iter().enumerate() {
            let returned = outgoing.iter().flat_map(|edge| &functions[edge.to].returns);
            for name in returned {
                grown |= mentions[caller].insert(name.clone());
            }
        }
        if !grown {
            break;
        }
        edges = read.edges(&mentions);
    }
    edges
}

impl Read<'_> {
    fn edges(&self, mentions: &[BTreeSet<String>]) -> Vec<Vec<Edge>> {
        let handed: Vec<usize> = (0..self.functions.len())
            .filter(|index| {
                let candidate = &self.functions[*index];
                candidate.test_code && candidate.implements.is_some()
            })
            .collect();
        self.functions
            .iter()
            .enumerate()
            .map(|(index, caller)| {
                let names = &mentions[index];
                let visible = visible_units(self.packages, self.units, caller.unit);
                let called = caller.calls.iter().flat_map(|call| {
                    let line = match call {
                        Call::Path { line, .. } | Call::Method { line, .. } => *line,
                    };
                    self.callees(caller, names, &visible, call)
                        .into_iter()
                        .map(move |to| Edge { to, line })
                });
                let handed_on = handed
                    .iter()
                    .copied()
                    .filter(|to| {
                        visible.contains(&self.functions[*to].unit)
                            && handed_on(names, &self.functions[*to])
                    })
                    .map(|to| Edge {
                        to,
                        line: caller.line,
                    });
                called.chain(handed_on).collect()
            })
            .collect()
    }
}

/// The units a function in `unit` can call into: its own, and the libraries of its package and
/// of the workspace's packages that package depends on.
fn visible_units(packages: &[Package], units: &[Unit], unit: usize) -> Vec<usize> {
    let package = &packages[units[unit].package];
    let mut visible = vec![unit];
    for (index, candidate) in units.iter().enumerate() {
        let library = candidate.kind == Kind::Library && index != unit;
        let own = candidate.package == units[unit].package;
        let dependency = package
            .dependencies
            .contains(&packages[candidate.package].name);
        if library && (own || dependency) {
            visible.push(index);
        }
    }
    visible
}

fn library_of(packages: &[Package], units: &[Unit], name: &str) -> Option<usize> {
    units
        .iter()
        .position(|unit| unit.kind == Kind::Library && packages[unit.package].name == name)
}

/// What a call is read against: the workspace's packages, their units and every function, by
/// name.
struct Read<'a> {
    packages: &'a [Package],
    units: &'a [Unit],
    functions: &'a [Function],
    by_name: BTreeMap<&'a str, Vec<usize>>,
}

impl Read<'_> {
    fn callees(
        &self,
        caller: &Function,
        mentions: &BTreeSet<String>,
        visible: &[usize],
        call: &Call,
    ) -> Vec<usize> {
        let name = match call {
            Call::Method { name, .. } => name.as_str(),
            Call::Path { segments, .. } => segments.last().map_or("", String::as_str),
        };
        let named = self.by_name.get(name).map_or(&[][..], Vec::as_slice);
        // A test module of another unit isn't built into this one.
        let reachable =
            |candidate: &Function| !candidate.test_code || candidate.unit == caller.unit;
        let found = named.iter().copied().filter(|index| {
            let candidate = &self.functions[*index];
            reachable(candidate)
                && match call {
                    Call::Method { .. } => {
                        candidate.method
                            && visible.contains(&candidate.unit)
                            && names_type_of(caller, mentions, candidate)
                    }
                    Call::Path { segments, .. } => {
                        named_by(self.packages, self.units, caller, candidate, segments)
                    }
                }
        });
        // A bare `helper()` names one in scope: the one in the nearest of the caller's module
        // and those around it. One brought in by a `use` has been expanded to its path already.
        match call {
            Call::Path { segments, .. } if segments.len() == 1 => {
                let around: Vec<usize> = found
                    .filter(|index| caller.module.starts_with(&self.functions[*index].module))
                    .collect();
                let nearest = around
                    .iter()
                    .map(|index| self.functions[*index].module.len())
                    .max();
                around
                    .into_iter()
                    .filter(|index| Some(self.functions[*index].module.len()) == nearest)
                    .collect()
            }
            _ => found.collect(),
        }
    }
}

/// Whether a method call in `caller` can reach `candidate`: a method of the caller's own type, or
/// of a type or trait the caller names. A call through a trait reaches every implementation of it
/// outside test code; a test's own implementation is reached from where the test names its type.
fn names_type_of(caller: &Function, mentions: &BTreeSet<String>, candidate: &Function) -> bool {
    let Some(owner) = &candidate.owner else {
        return false;
    };
    let through_trait = !candidate.test_code
        && candidate
            .implements
            .as_ref()
            .is_some_and(|implemented| mentions.contains(implemented));
    caller.owner.as_ref() == Some(owner) || mentions.contains(owner) || through_trait
}

/// The trait methods of the test code's own types that `caller` names, as a value it hands on
/// may have them called anywhere: a test's fake host is run by the code it's given to.
fn handed_on(mentions: &BTreeSet<String>, candidate: &Function) -> bool {
    candidate
        .owner
        .as_ref()
        .is_some_and(|owner| mentions.contains(owner))
}

/// Whether the path `segments`, written in `caller`, can name `candidate`.
fn named_by(
    packages: &[Package],
    units: &[Unit],
    caller: &Function,
    candidate: &Function,
    segments: &[String],
) -> bool {
    let Some((name, qualifiers)) = segments.split_last() else {
        return false;
    };
    if &candidate.name != name {
        return false;
    }
    let first = segments[0].as_str();
    let unit = match first {
        "std" | "core" | "alloc" => return false,
        _ if segments.len() > 1 => library_of(packages, units, first).unwrap_or(caller.unit),
        _ => caller.unit,
    };
    if candidate.unit != unit {
        return false;
    }
    match qualifiers.last().map(String::as_str) {
        None => candidate.owner.is_none(),
        Some("Self") => candidate.owner == caller.owner,
        Some(qualifier) => {
            let in_module = candidate.owner.is_none()
                && candidate
                    .module
                    .last()
                    .is_some_and(|last| last == qualifier);
            // `proptastic::for_all` may name one its root re-exports from any module.
            let crate_root = candidate.owner.is_none()
                && (qualifier == "crate" || library_of(packages, units, qualifier).is_some());
            candidate.owner.as_deref() == Some(qualifier) || in_module || crate_root
        }
    }
}

/// For each function, the next step on a shortest way to a banned thing: `Some(None)` for one
/// that does it itself, `Some(Some(edge))` for one that calls toward it, `None` for neither.
pub fn toward_banned(functions: &[Function], edges: &[Vec<Edge>]) -> Vec<Option<Option<Edge>>> {
    let mut callers: Vec<Vec<(usize, Edge)>> = vec![Vec::new(); functions.len()];
    for (from, outgoing) in edges.iter().enumerate() {
        for edge in outgoing {
            callers[edge.to].push((from, *edge));
        }
    }
    let mut next = vec![None; functions.len()];
    let mut queue = VecDeque::new();
    for (index, function) in functions.iter().enumerate() {
        if !function.banned.is_empty() {
            next[index] = Some(None);
            queue.push_back(index);
        }
    }
    while let Some(reached) = queue.pop_front() {
        for (caller, edge) in &callers[reached] {
            if next[*caller].is_none() {
                next[*caller] = Some(Some(*edge));
                queue.push_back(*caller);
            }
        }
    }
    next
}
