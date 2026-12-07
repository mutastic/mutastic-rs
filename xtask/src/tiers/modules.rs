//! A target's modules, read from its root file through every `mod` it declares, each with the
//! names its `use` items bring in.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use syn::{Attribute, Item, ItemMod, UseTree};

/// One module: where it is, what it imports, and its items.
#[derive(Default)]
pub struct Module {
    pub path: Vec<String>,
    pub file: PathBuf,
    /// Each name a `use` brings in, to the path it names.
    pub imports: BTreeMap<String, Vec<String>>,
    /// The paths of `use path::*`.
    pub globs: Vec<Vec<String>>,
    /// Inside `#[cfg(test)]`.
    pub cfg_test: bool,
    pub items: Vec<Item>,
}

/// Reads every module of the target whose root is `root`, the root module first.
pub fn read(root: &Path) -> Result<Vec<Module>, String> {
    let mut modules = Vec::new();
    let file = parse(root)?;
    let directory = root.parent().unwrap_or(Path::new(".")).to_path_buf();
    collect(
        Location {
            path: Vec::new(),
            file: root.to_path_buf(),
            directory,
            cfg_test: false,
            inline: false,
        },
        file.items,
        &mut modules,
    )?;
    Ok(modules)
}

fn parse(file: &Path) -> Result<syn::File, String> {
    let text = fs::read_to_string(file).map_err(|error| format!("{}: {error}", file.display()))?;
    syn::parse_file(&text).map_err(|error| format!("{}: {error}", file.display()))
}

/// Where a module's items are: its path, its file, and the directory its `mod x;` files are in.
struct Location {
    path: Vec<String>,
    file: PathBuf,
    directory: PathBuf,
    cfg_test: bool,
    /// An inline `mod x { … }`, not a file of its own.
    inline: bool,
}

fn collect(location: Location, items: Vec<Item>, modules: &mut Vec<Module>) -> Result<(), String> {
    let mut module = Module {
        path: location.path.clone(),
        file: location.file.clone(),
        cfg_test: location.cfg_test,
        ..Module::default()
    };
    let mut children = Vec::new();
    for item in items {
        match item {
            Item::Use(declaration) => import(&declaration.tree, Vec::new(), &mut module),
            Item::Mod(declared) => children.push(declared),
            item => module.items.push(item),
        }
    }
    modules.push(module);
    for child in children {
        let (location, items) = child_of(&location, child)?;
        collect(location, items, modules)?;
    }
    Ok(())
}

/// A `mod`'s location and items: inline, or from the file `#[path]` or its name points to.
fn child_of(parent: &Location, child: ItemMod) -> Result<(Location, Vec<Item>), String> {
    let name = child.ident.to_string();
    let mut path = parent.path.clone();
    path.push(name.clone());
    let cfg_test = parent.cfg_test || is_cfg_test(&child.attrs);
    if let Some((_, items)) = child.content {
        // `#[path = "."] mod e2e { … }` keeps its modules' files where the file it's in is.
        let named = path_attribute(&child.attrs).unwrap_or_else(|| name.clone());
        let directory = joined(&parent.directory, &named);
        let location = Location {
            path,
            file: parent.file.clone(),
            directory,
            cfg_test,
            inline: true,
        };
        return Ok((location, items));
    }
    let explicit = path_attribute(&child.attrs);
    let file = match &explicit {
        // From a file's own items, a path is from the file's directory; from an inline module's,
        // from the directory its name gives it.
        Some(explicit) if parent.inline => parent.directory.join(explicit),
        Some(explicit) => parent
            .file
            .parent()
            .unwrap_or(Path::new("."))
            .join(explicit),
        None => {
            let flat = parent.directory.join(format!("{name}.rs"));
            if flat.exists() {
                flat
            } else {
                parent.directory.join(&name).join("mod.rs")
            }
        }
    };
    // A file named by `#[path]` keeps its modules beside it, as a `mod.rs` does.
    let directory = if explicit.is_some() || file.file_name().is_some_and(|base| base == "mod.rs") {
        file.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        file.with_extension("")
    };
    let items = parse(&file)?.items;
    Ok((
        Location {
            path,
            file,
            directory,
            cfg_test,
            inline: false,
        },
        items,
    ))
}

/// `relative` from `base`, without the `.`s a `#[path = "."]` adds.
fn joined(base: &Path, relative: &str) -> PathBuf {
    let parts = Path::new(relative).components();
    let kept = parts.filter(|part| *part != std::path::Component::CurDir);
    kept.fold(base.to_path_buf(), |path, part| path.join(part))
}

/// Whether attributes include `#[cfg(test)]`.
pub fn is_cfg_test(attributes: &[Attribute]) -> bool {
    attributes.iter().any(|attribute| {
        attribute.path().is_ident("cfg")
            && attribute
                .parse_args::<syn::Meta>()
                .is_ok_and(|meta| meta.path().is_ident("test"))
    })
}

fn path_attribute(attributes: &[Attribute]) -> Option<String> {
    attributes
        .iter()
        .find(|attribute| attribute.path().is_ident("path"))
        .and_then(|attribute| match &attribute.meta {
            syn::Meta::NameValue(pair) => match &pair.value {
                syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(text),
                    ..
                }) => Some(text.value()),
                _ => None,
            },
            _ => None,
        })
}

/// Adds what a `use` tree brings in to `imports` and `globs`.
pub fn import(tree: &UseTree, prefix: Vec<String>, module: &mut Module) {
    import_into(tree, prefix, &mut module.imports, &mut module.globs);
}

/// Adds what a `use` tree brings in, under the path `prefix` it's nested in.
pub fn import_into(
    tree: &UseTree,
    mut prefix: Vec<String>,
    imports: &mut BTreeMap<String, Vec<String>>,
    globs: &mut Vec<Vec<String>>,
) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            import_into(&path.tree, prefix, imports, globs);
        }
        UseTree::Name(name) if name.ident == "self" => {
            if let Some(last) = prefix.last() {
                imports.insert(last.clone(), prefix.clone());
            }
        }
        UseTree::Name(name) => {
            prefix.push(name.ident.to_string());
            imports.insert(name.ident.to_string(), prefix);
        }
        UseTree::Rename(rename) => {
            let alias = rename.rename.to_string();
            if rename.ident != "self" {
                prefix.push(rename.ident.to_string());
            }
            imports.insert(alias, prefix);
        }
        UseTree::Glob(_) => globs.push(prefix),
        UseTree::Group(group) => {
            for tree in &group.items {
                import_into(tree, prefix.clone(), imports, globs);
            }
        }
    }
}
