//! Paths a manifest gives that leave the workspace, `shared = { path = "../shared" }`. The copy is
//! in another directory, `target/mutastic/copy`, where `../shared` is nothing, so its manifests
//! name each from where it is. One inside the workspace is in the copy too, and stays the copy's.

use std::path::{Component, Path, PathBuf};

/// `manifest`, the `Cargo.toml` in `dir` of the workspace at `workspace`, with each `path` that
/// leaves the workspace written whole.
pub fn named_whole(manifest: &str, workspace: &Path, dir: &Path) -> String {
    let mut written = String::with_capacity(manifest.len());
    let mut rest = manifest;
    while let Some((before, quoted)) = to_the_next_path(rest) {
        written.push_str(before);
        let Some((given, length)) = string(quoted) else {
            rest = quoted;
            continue;
        };
        match whole(given, workspace, dir) {
            Some(path) => written.push_str(&literal(&path)),
            None => written.push_str(&quoted[..length]),
        }
        rest = &quoted[length..];
    }
    written.push_str(rest);
    written
}

/// `text` split where the value of its next `path` key starts; none when there's no more.
fn to_the_next_path(text: &str) -> Option<(&str, &str)> {
    let mut from = 0;
    while let Some(found) = text[from..].find("path") {
        let start = from + found;
        from = start + "path".len();
        let own_key =
            !text[..start].ends_with(|c: char| c.is_alphanumeric() || "-_\"'".contains(c));
        let value = text[from..]
            .trim_start_matches([' ', '\t'])
            .strip_prefix('=')
            .map(|value| value.trim_start_matches([' ', '\t']));
        if let Some(value) = value.filter(|_| own_key) {
            return Some(text.split_at(text.len() - value.len()));
        }
    }
    None
}

/// The string `text` starts with, and how long it is with its quotes. None for one with an escape,
/// which a path here hardly has, or for no string.
fn string(text: &str) -> Option<(&str, usize)> {
    let quote = text.chars().next().filter(|c| ['"', '\''].contains(c))?;
    let given = text[1..].split(quote).next()?;
    let ends = text[1 + given.len()..].starts_with(quote);
    (ends && !given.contains(['\n', '\\'])).then_some((given, given.len() + 2))
}

/// Where `given` is, from `dir` of the workspace at `workspace`, when it's outside it; none when
/// it's inside, or whole already.
fn whole(given: &str, workspace: &Path, dir: &Path) -> Option<PathBuf> {
    if Path::new(given).is_absolute() {
        return None;
    }
    let mut path = workspace.to_path_buf();
    for part in dir.join(given).components() {
        match part {
            Component::ParentDir => {
                path.pop();
            }
            Component::Normal(name) => path.push(name),
            _ => {}
        }
    }
    (!path.starts_with(workspace)).then_some(path)
}

/// `path` as a TOML string. Windows' `\\?\` before a whole path is left off, as Cargo writes none.
fn literal(path: &Path) -> String {
    let shown = path.display().to_string();
    let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown);
    if shown.contains('\'') {
        format!("\"{}\"", shown.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        format!("'{shown}'")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(root: &str, dir: &str, manifest: &str) -> String {
        named_whole(manifest, Path::new(root), Path::new(dir))
    }

    #[test]
    fn a_path_that_stays_in_the_workspace_is_as_written() {
        for kept in [
            "a = { path = \"../b\" }",
            "a = { path = \"../../app/b\" }",
            "a.path = '../b'\n[lib]\npath = \"src/x.rs\"",
            "a = { path = \"/elsewhere/b\" }",
            "subpath = \"../../b\"\n\"path\" = \"../../b\"",
            "path = 3\npath",
            "path = \"../../unclosed\n",
        ] {
            assert_eq!(at("/w/app", "part", kept), kept);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_leaves_it_is_named_from_where_it_is() {
        for (dir, given, written) in [
            (
                "",
                "a = { path = \"../b\", features = [\"x\"] }\n",
                "a = { path = '/w/b', features = [\"x\"] }\n",
            ),
            ("part", "a.path='../../b/c'", "a.path='/w/b/c'"),
            (
                "",
                "a = { path = \"../b\" }\nc = { path = \"c\" }\n[lib]\npath =\t\"./../d.rs\"",
                "a = { path = '/w/b' }\nc = { path = \"c\" }\n[lib]\npath =\t'/w/d.rs'",
            ),
        ] {
            assert_eq!(at("/w/app", dir, given), written);
        }
        assert_eq!(at("/it's/app", "", "path = \"../b\""), "path = \"/it's/b\"");
    }
}
