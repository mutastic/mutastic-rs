//! What one function's body does that the tiers care about: the calls it makes, and the banned
//! things it does itself.

use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{Span, TokenStream, TokenTree};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Macro, Token};

use super::modules::import_into;

/// A call a function makes: by path, `helper()` or `Fixture::build()`, or by method, `.run()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Call {
    Path { segments: Vec<String>, line: usize },
    Method { name: String, line: usize },
}

/// Something a unit test may not do, and the line it's on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Banned {
    pub what: String,
    pub line: usize,
}

/// What a body does: its calls, unexpanded, and what it does that's banned outright.
#[derive(Debug, Default)]
pub struct Facts {
    pub calls: Vec<Call>,
    pub banned: Vec<Banned>,
    /// Every name the function writes, in its signature or its body: a method call is taken to
    /// reach the methods of the types and traits it names.
    pub mentions: BTreeSet<String>,
    /// The environment variables whose `if` lets the function write into the sources: a bless
    /// mode, `if env::var_os("BLESS").is_some() { fs::write(golden, …) }`, which no tier sets.
    pub blessed_by: BTreeSet<String>,
    /// Every string it writes, as an end-to-end test names the ignored test it runs again.
    pub strings: BTreeSet<String>,
}

/// Paths a unit test may not reach, each with why, matched against a path's leading segments
/// once its first is expanded through the `use` items in scope.
const BANNED: &[(&[&str], &str)] = &[
    (
        &["std", "process", "Command"],
        "starts a process (std::process::Command)",
    ),
    (&["tokio", "process"], "starts a process (tokio::process)"),
    (
        &["std", "net", "TcpStream"],
        "opens a connection (std::net::TcpStream)",
    ),
    (
        &["std", "net", "TcpListener"],
        "opens a connection (std::net::TcpListener)",
    ),
    (
        &["std", "net", "UdpSocket"],
        "opens a connection (std::net::UdpSocket)",
    ),
    (
        &["std", "os", "unix", "net"],
        "opens a connection (std::os::unix::net)",
    ),
    (&["tokio", "net"], "opens a connection (tokio::net)"),
    (&["std", "thread", "sleep"], "sleeps (std::thread::sleep)"),
    (&["tokio", "time", "sleep"], "sleeps (tokio::time::sleep)"),
    (
        &["tokio", "time", "sleep_until"],
        "sleeps (tokio::time::sleep_until)",
    ),
];

/// The calls that write a file or directory, each with which of its arguments is the path written.
const WRITES: &[(&[&str], usize)] = &[
    (&["std", "fs", "write"], 0),
    (&["std", "fs", "create_dir"], 0),
    (&["std", "fs", "create_dir_all"], 0),
    (&["std", "fs", "copy"], 1),
    (&["std", "fs", "rename"], 1),
    (&["std", "fs", "remove_file"], 0),
    (&["std", "fs", "remove_dir_all"], 0),
    (&["std", "fs", "File", "create"], 0),
];

/// Reads a function body, expanding each path's first segment with `expand`.
pub fn of(
    signature: &syn::Signature,
    body: &Block,
    expand: &dyn Fn(&[String]) -> Vec<String>,
) -> Facts {
    let mut local = Imports::default();
    collect_uses(body, &mut local);
    let mut reader = Reader {
        blessing: Vec::new(),
        from_environment: BTreeMap::new(),
        expand,
        local,
        facts: Facts::default(),
        loops: Vec::new(),
        sources: BTreeSet::new(),
    };
    reader.visit_block(body);
    let mut words = Words::default();
    words.read(quote::ToTokens::to_token_stream(signature));
    words.read(quote::ToTokens::to_token_stream(body));
    reader.facts.mentions = words.names;
    strings_in(
        quote::ToTokens::to_token_stream(body),
        &mut reader.facts.strings,
    );
    reader.facts
}

/// Every name written in some tokens.
pub fn names_in(tokens: TokenStream) -> BTreeSet<String> {
    let mut words = Words::default();
    words.read(tokens);
    words.names
}

/// What a loop does with the clock: where it reads it, and whether it also waits or polls, which
/// together make a busy wait.
#[derive(Default)]
struct Loop {
    reads_clock: Option<Span>,
    waits: bool,
}

/// The calls that wait a while, or poll, inside a loop that reads the clock.
const WAITS: &[&str] = &[
    "wait_timeout",
    "wait_timeout_while",
    "recv_timeout",
    "park_timeout",
    "yield_now",
    "spin_loop",
    "try_recv",
    "try_wait",
    "try_lock",
];

#[derive(Default)]
struct Imports {
    names: BTreeMap<String, Vec<String>>,
    globs: Vec<Vec<String>>,
}

/// The `use` items written inside a body, which apply to the whole of it here.
fn collect_uses(body: &Block, imports: &mut Imports) {
    struct Uses<'a>(&'a mut Imports);
    impl<'ast> Visit<'ast> for Uses<'_> {
        fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
            import_into(&item.tree, Vec::new(), &mut self.0.names, &mut self.0.globs);
        }
    }
    Uses(imports).visit_block(body);
}

struct Reader<'a> {
    expand: &'a dyn Fn(&[String]) -> Vec<String>,
    local: Imports,
    facts: Facts,
    /// The loops the visitor is inside, innermost last.
    loops: Vec<Loop>,
    /// Locals bound to a path in the source tree, which a write mustn't take.
    sources: BTreeSet<String>,
    /// The environment variables of the bless modes the visitor is inside, innermost last.
    blessing: Vec<BTreeSet<String>>,
    /// Locals bound to what the environment says, `let writing = env::var_os("BLESS").is_some()`,
    /// with the variables each read.
    from_environment: BTreeMap<String, BTreeSet<String>>,
}

fn line(span: Span) -> usize {
    span.start().line
}

/// Why a unit test may not reach a path, if it may not.
pub fn banned_reason(path: &[String]) -> Option<&'static str> {
    BANNED
        .iter()
        .find(|(prefix, _)| starts_with(path, prefix))
        .map(|(_, why)| *why)
}

fn starts_with(path: &[String], prefix: &[&str]) -> bool {
    path.len() >= prefix.len()
        && path
            .iter()
            .zip(prefix)
            .all(|(segment, part)| segment == part)
}

impl Reader<'_> {
    fn full_path(&self, path: &syn::Path) -> Vec<String> {
        let segments: Vec<String> = path
            .segments
            .iter()
            .map(|segment| segment.ident.to_string())
            .collect();
        match segments
            .first()
            .and_then(|first| self.local.names.get(first))
        {
            Some(imported) => {
                let mut full = imported.clone();
                full.extend(segments.into_iter().skip(1));
                (self.expand)(&full)
            }
            None => (self.expand)(&segments),
        }
    }

    fn read_clock(&mut self, span: Span) {
        if let Some(innermost) = self.loops.last_mut() {
            innermost.reads_clock.get_or_insert(span);
        }
    }

    fn wait(&mut self) {
        if let Some(innermost) = self.loops.last_mut() {
            innermost.waits = true;
        }
    }

    /// Leaves a loop: one that reads the clock and waits is a busy wait, and what it did is
    /// also done by the loop around it.
    fn end_loop(&mut self) {
        let Some(ended) = self.loops.pop() else {
            return;
        };
        if let (Some(span), true) = (ended.reads_clock, ended.waits) {
            self.ban(
                "waits on the clock (a loop that reads Instant and waits)",
                span,
            );
            return;
        }
        if let Some(outer) = self.loops.last_mut() {
            outer.waits |= ended.waits;
            outer.reads_clock = outer.reads_clock.or(ended.reads_clock);
        }
    }

    /// The variables an `if`'s condition reads from the environment, itself or through a local
    /// bound to them, when it reads any: the condition of a bless mode.
    fn bless_mode(&self, condition: &Expr) -> Option<BTreeSet<String>> {
        let mut names = Words::default();
        names.read(quote::ToTokens::to_token_stream(condition));
        let through_locals: BTreeSet<String> = names
            .names
            .iter()
            .filter_map(|name| self.from_environment.get(name))
            .flatten()
            .cloned()
            .collect();
        match read_variables(condition) {
            Some(read) => Some(read.into_iter().chain(through_locals).collect()),
            None => (!through_locals.is_empty()).then_some(through_locals),
        }
    }

    fn ban(&mut self, what: &str, span: Span) {
        self.facts.banned.push(Banned {
            what: what.to_owned(),
            line: line(span),
        });
    }

    fn check_path(&mut self, full: &[String], span: Span) {
        if let Some(why) = banned_reason(full) {
            self.ban(why, span);
        }
        if starts_with(full, &["std", "time", "Instant", "now"]) {
            self.read_clock(span);
        }
        if full
            .last()
            .is_some_and(|last| WAITS.contains(&last.as_str()))
        {
            self.wait();
        }
    }

    /// Whether an expression names the source tree: `CARGO_MANIFEST_DIR`, the current directory,
    /// or a local bound to one, unless it goes on into the build directory.
    fn names_sources(&self, tokens: TokenStream) -> bool {
        let mut words = Words::default();
        words.read(tokens);
        let into_sources = words.names.contains("CARGO_MANIFEST_DIR")
            || words.names.contains("current_dir")
            || words.names.iter().any(|word| self.sources.contains(word));
        into_sources && !words.into_build
    }

    fn check_write(
        &mut self,
        full: &[String],
        arguments: &Punctuated<Expr, Token![,]>,
        span: Span,
    ) {
        let written = WRITES
            .iter()
            .find(|(write, _)| full == *write)
            .and_then(|(_, path)| arguments.iter().nth(*path));
        let into_sources =
            written.is_some_and(|path| self.names_sources(quote::ToTokens::to_token_stream(path)));
        if !into_sources {
            return;
        }
        match self.blessing.last() {
            Some(variables) => self.facts.blessed_by.extend(variables.iter().cloned()),
            None => self.ban("writes into the source tree", span),
        }
    }
}

/// The variables an `if`'s condition reads from the environment, when it reads any:
/// `std::env::var_os("BLESS").is_some()` reads `BLESS`.
fn read_variables(condition: &Expr) -> Option<BTreeSet<String>> {
    let mut words = Words::default();
    words.read(quote::ToTokens::to_token_stream(condition));
    let reads = words.names.contains("var_os")
        || (words.names.contains("env") && words.names.contains("var"));
    let mut strings = BTreeSet::new();
    strings_in(quote::ToTokens::to_token_stream(condition), &mut strings);
    reads.then_some(strings)
}

/// Every string literal in some tokens, without its quotes.
fn strings_in(tokens: TokenStream, strings: &mut BTreeSet<String>) {
    for token in tokens {
        match token {
            TokenTree::Group(group) => strings_in(group.stream(), strings),
            TokenTree::Literal(literal) => {
                let text = literal.to_string();
                if let Some(inner) = text
                    .strip_prefix('"')
                    .and_then(|rest| rest.strip_suffix('"'))
                {
                    strings.insert(inner.to_owned());
                }
            }
            _ => {}
        }
    }
}

/// The names in an expression, and whether a string in it goes into the build directory.
#[derive(Default)]
struct Words {
    names: BTreeSet<String>,
    into_build: bool,
}

impl Words {
    fn read(&mut self, tokens: TokenStream) {
        for token in tokens {
            match token {
                TokenTree::Group(group) => self.read(group.stream()),
                TokenTree::Ident(ident) => {
                    let name = ident.to_string();
                    self.into_build |= name == "CARGO_TARGET_TMPDIR" || name == "OUT_DIR";
                    self.names.insert(name);
                }
                TokenTree::Literal(literal) => {
                    let text = literal.to_string();
                    // `env!("CARGO_MANIFEST_DIR")` names it in a string.
                    self.names.insert(text.trim_matches('"').to_owned());
                    self.into_build |= text
                        .trim_matches('"')
                        .split('/')
                        .any(|part| part == "target");
                }
                TokenTree::Punct(_) => {}
            }
        }
    }
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_expr_path(&mut self, expression: &'ast syn::ExprPath) {
        let full = self.full_path(&expression.path);
        let span = expression
            .path
            .segments
            .first()
            .map_or_else(Span::call_site, |s| s.ident.span());
        self.check_path(&full, span);
        visit::visit_expr_path(self, expression);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        if let Expr::Path(function) = &*call.func {
            let full = self.full_path(&function.path);
            let span = function
                .path
                .segments
                .last()
                .map_or_else(Span::call_site, |s| s.ident.span());
            self.check_write(&full, &call.args, span);
            self.facts.calls.push(Call::Path {
                segments: full,
                line: line(span),
            });
        }
        visit::visit_expr_call(self, call);
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let name = call.method.to_string();
        if name == "elapsed" {
            self.read_clock(call.method.span());
        }
        if WAITS.contains(&name.as_str()) {
            self.wait();
        }
        self.facts.calls.push(Call::Method {
            name,
            line: line(call.method.span()),
        });
        visit::visit_expr_method_call(self, call);
    }

    fn visit_expr_if(&mut self, expression: &'ast syn::ExprIf) {
        self.visit_expr(&expression.cond);
        let blessed = self.bless_mode(&expression.cond);
        let inside = blessed.is_some();
        self.blessing.extend(blessed);
        self.visit_block(&expression.then_branch);
        if inside {
            self.blessing.pop();
        }
        if let Some((_, otherwise)) = &expression.else_branch {
            self.visit_expr(otherwise);
        }
    }

    fn visit_expr_loop(&mut self, expression: &'ast syn::ExprLoop) {
        self.loops.push(Loop::default());
        visit::visit_expr_loop(self, expression);
        self.end_loop();
    }

    fn visit_expr_for_loop(&mut self, expression: &'ast syn::ExprForLoop) {
        self.loops.push(Loop::default());
        visit::visit_expr_for_loop(self, expression);
        self.end_loop();
    }

    fn visit_expr_while(&mut self, expression: &'ast syn::ExprWhile) {
        self.loops.push(Loop::default());
        visit::visit_expr_while(self, expression);
        self.end_loop();
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        if let (syn::Pat::Ident(binding), Some(init)) = (&local.pat, &local.init) {
            let name = binding.ident.to_string();
            let from_sources = self.names_sources(quote::ToTokens::to_token_stream(&init.expr));
            self.sources.extend(from_sources.then(|| name.clone()));
            if let Some(variables) = read_variables(&init.expr) {
                self.from_environment.insert(name, variables);
            }
        }
        visit::visit_local(self, local);
    }

    fn visit_macro(&mut self, invocation: &'ast Macro) {
        // A macro's arguments are tokens to syn: read them as expressions, as `assert!` and
        // `format!` take them, or as statements, as a block-like macro's body is.
        let parser = Punctuated::<Expr, Token![,]>::parse_terminated;
        if let Ok(expressions) = invocation.parse_body_with(parser) {
            for expression in &expressions {
                self.visit_expr(expression);
            }
        } else if let Ok(statements) = invocation.parse_body_with(Block::parse_within) {
            for statement in &statements {
                self.visit_stmt(statement);
            }
        }
        visit::visit_macro(self, invocation);
    }

    fn visit_item(&mut self, item: &'ast syn::Item) {
        // A function written inside a body is read as part of it: nothing else can call it.
        if let syn::Item::Fn(function) = item {
            self.visit_block(&function.block);
        }
    }
}
