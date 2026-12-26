//! Paths a manifest or a source gives that leave the workspace, `shared = { path = "../shared" }`
//! or `#[path = "../../shared/rates.rs"] mod rates;`. The copy is in another directory,
//! `target/mutastic/copy`, where `../shared` is nothing, so its files name each from where it is.
//! One inside the workspace is in the copy too, and stays the copy's.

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

/// What a source names a file with, from its own directory.
const NAMES_A_FILE: [&str; 4] = ["#[path", "include!", "include_str!", "include_bytes!"];

/// `source`, a Rust file in `dir` of the workspace at `workspace`, with each file it names that's
/// outside the workspace named whole. Only one that's there: anything else, in a comment say, or a
/// path from an inline module's directory, stays as written. No line is added.
pub fn sources_named_whole(source: &str, workspace: &Path, dir: &Path) -> String {
    if !source.contains("..") {
        return source.to_string();
    }
    let mut written = String::with_capacity(source.len());
    let mut rest = source;
    while let Some((before, quoted)) = to_the_next_file(rest) {
        written.push_str(before);
        let Some((given, length)) = string(quoted) else {
            rest = quoted;
            continue;
        };
        match whole(given, workspace, dir).filter(|path| path.is_file()) {
            // `/` between its parts on Windows too, which takes it, so nothing needs escaping.
            Some(path) => {
                let shown = path.display().to_string();
                let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown);
                let shown = if cfg!(windows) {
                    shown.replace('\\', "/")
                } else {
                    shown.replace('\\', "\\\\").replace('"', "\\\"")
                };
                written.push('"');
                written.push_str(&shown);
                written.push('"');
            }
            None => written.push_str(&quoted[..length]),
        }
        rest = &quoted[length..];
    }
    written.push_str(rest);
    written
}

/// `text` split where the next string that names a file starts; none when there's no more.
fn to_the_next_file(text: &str) -> Option<(&str, &str)> {
    let mut from = 0;
    loop {
        let (start, name) = NAMES_A_FILE
            .iter()
            .filter_map(|name| text[from..].find(name).map(|found| (from + found, name)))
            .min()?;
        from = start + name.len();
        let value = text[from..]
            .trim_start()
            .strip_prefix(['=', '(', '[', '{'])
            .map(str::trim_start);
        if let Some(value) = value.filter(|value| value.starts_with('"')) {
            return Some(text.split_at(text.len() - value.len()));
        }
    }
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

    #[test]
    fn a_source_names_whole_only_the_files_outside_that_are_there() {
        let top =
            std::env::temp_dir().join(format!("mutastic-outside-named-{}", std::process::id()));
        std::fs::create_dir_all(top.join("w/src")).unwrap();
        for file in ["rates.rs", "note.txt", "w/in.rs"] {
            std::fs::write(top.join(file), "").unwrap();
        }
        let source = "#[path = \"../../rates.rs\"]\nmod rates;\n\
             #[path = \"../in.rs\"] mod inside;\n\
             const A: &str = include_str!( \"../../note.txt\" );\n\
             const B: &str = include_str!(\"../../missing.txt\");\n\
             const C: &str = include_str!(concat!(\"../../note.txt\"));\n\
             let path = \"../../rates.rs\"; // include_bytes!\n";
        let named = sources_named_whole(source, &top.join("w"), Path::new("src"));
        std::fs::remove_dir_all(&top).ok();
        let at = |file: &str| top.join(file).display().to_string().replace('\\', "/");
        let expected = source
            .replacen("../../rates.rs", &at("rates.rs"), 1)
            .replacen("../../note.txt", &at("note.txt"), 1);
        assert_eq!(named, expected);
        let none = "fn f() { include!(x) }";
        assert_eq!(sources_named_whole(none, &top, Path::new("")), none);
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
