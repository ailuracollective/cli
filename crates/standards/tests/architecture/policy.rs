use std::collections::{BTreeMap, BTreeSet};

use proc_macro2::{TokenStream, TokenTree};
use syn::visit::{self, Visit};
use syn::{Attribute, Expr, ImplItem, Item, Member, TraitItem, UseTree};

use super::{Module, Names, only_test};

type Bindings = BTreeMap<Names, Names>;

const LEGACY: &[&str] = &[
    "RawCommand",
    "RawCommandHandler",
    "register_raw",
    "register_raw_with_formats",
    "RunContext",
    "builtin_registry",
    "with_reported",
    "is_reported",
    "reported",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Layer {
    Cli,
    Composition,
    Core,
    Domain,
    Application,
    Commands,
    Infrastructure,
    StandardsRoot,
}

fn is_domain_crate(name: &str) -> bool {
    matches!(name, "standards" | "factory_daemon")
}

fn layer(name: &[String]) -> Layer {
    match name[0].as_str() {
        "cli_core" => Layer::Core,
        krate if is_domain_crate(krate) => match name.get(1).map(String::as_str) {
            Some("domain") => Layer::Domain,
            Some("application") => Layer::Application,
            Some("commands") => Layer::Commands,
            Some("infrastructure") => Layer::Infrastructure,
            Some("bootstrap") => Layer::Composition,
            _ => Layer::StandardsRoot,
        },
        "cli" if name.get(1).is_some_and(|name| name == "bootstrap") => Layer::Composition,
        _ => Layer::Cli,
    }
}

pub(super) fn validate(modules: &[Module]) -> Vec<String> {
    let mut aliases = Bindings::new();
    for module in modules {
        collect_bindings(&module.items, &module.name, &mut aliases);
    }
    let mut violations = BTreeSet::new();
    let mut declarations = BTreeSet::new();
    let mut implementations = BTreeSet::new();
    for module in modules {
        let mut visitor = Checks {
            module,
            aliases: aliases.clone(),
            violations: &mut violations,
            declarations: &mut declarations,
            implementations: &mut implementations,
        };
        for item in &module.items {
            visitor.visit_item(item);
        }
    }
    for missing in declarations.difference(&implementations) {
        let owner = missing.first().map(String::as_str).unwrap_or("unknown");
        violations.insert(format!(
            "{owner}::infrastructure: no adapter implements {}",
            missing.join("::")
        ));
    }
    violations.into_iter().collect()
}

fn strings(path: &syn::Path) -> Names {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect()
}

fn use_paths(tree: &UseTree, prefix: &mut Names, consumer: &mut impl FnMut(Names, Option<String>)) {
    match tree {
        UseTree::Path(path) => {
            prefix.push(path.ident.to_string());
            use_paths(&path.tree, prefix, consumer);
            prefix.pop();
        }
        UseTree::Group(group) => {
            for item in &group.items {
                use_paths(item, prefix, consumer);
            }
        }
        UseTree::Glob(_) => consumer(prefix.clone(), None),
        UseTree::Name(name) if name.ident == "self" => {
            consumer(prefix.clone(), prefix.last().cloned())
        }
        UseTree::Name(name) => {
            let name = name.ident.to_string();
            let mut full = prefix.clone();
            full.push(name.clone());
            consumer(full, Some(name));
        }
        UseTree::Rename(rename) => {
            let mut full = prefix.clone();
            if rename.ident != "self" {
                full.push(rename.ident.to_string());
            }
            consumer(full, Some(rename.rename.to_string()));
        }
    }
}

fn qualify(path: &[String], module: &[String]) -> Names {
    let Some(first) = path.first() else {
        return path.to_vec();
    };
    match first.as_str() {
        "crate" => [module[..1].to_vec(), path[1..].to_vec()].concat(),
        "self" => [module.to_vec(), path[1..].to_vec()].concat(),
        "super" => {
            let ups = path
                .iter()
                .take_while(|segment| *segment == "super")
                .count();
            let parent = module.len().saturating_sub(ups).max(1);
            [module[..parent].to_vec(), path[ups..].to_vec()].concat()
        }
        _ => path.to_vec(),
    }
}

fn collect_bindings<'a>(
    items: impl IntoIterator<Item = &'a Item>,
    module: &[String],
    aliases: &mut Bindings,
) {
    let mut bind = |name: String, path: Names| {
        let mut key = module.to_vec();
        key.push(name);
        let target = qualify(&path, module);
        if key != target {
            aliases.insert(key, target);
        }
    };
    for item in items {
        match item {
            Item::Use(item) if !only_test(&item.attrs) => {
                use_paths(&item.tree, &mut Vec::new(), &mut |path, alias| {
                    if let Some(alias) = alias {
                        bind(alias, path);
                    }
                })
            }
            Item::ExternCrate(item) if !only_test(&item.attrs) => {
                let name = item.ident.to_string();
                let alias = item
                    .rename
                    .as_ref()
                    .map_or_else(|| name.clone(), |(_, alias)| alias.to_string());
                bind(alias, vec![name]);
            }
            _ => {}
        }
    }
}

struct Checks<'a> {
    module: &'a Module,
    aliases: Bindings,
    violations: &'a mut BTreeSet<String>,
    declarations: &'a mut BTreeSet<Names>,
    implementations: &'a mut BTreeSet<Names>,
}

impl Checks<'_> {
    fn violation(&mut self, rule: &str, path: &[String]) {
        self.violations.insert(format!(
            "{}: {rule}: {}",
            self.module.file.display(),
            path.join("::")
        ));
    }

    fn canonical(&self, path: &[String]) -> Names {
        let mut resolved = qualify(path, &self.module.name);
        if path.is_empty() {
            return resolved;
        }
        if resolved == path && !path[0].contains("::") {
            let mut key = self.module.name.clone();
            key.push(path[0].clone());
            if let Some(target) = self.aliases.get(&key) {
                resolved = [target.clone(), path[1..].to_vec()].concat();
            }
        }
        let mut seen = BTreeSet::new();
        while seen.insert(resolved.clone()) {
            let Some((target, suffix)) = (1..=resolved.len()).rev().find_map(|index| {
                self.aliases
                    .get(&resolved[..index])
                    .map(|target| (target, &resolved[index..]))
            }) else {
                break;
            };
            resolved = [target.clone(), suffix.to_vec()].concat();
        }
        resolved
    }

    fn check_ident(&mut self, ident: &syn::Ident) {
        let name = ident.to_string();
        if LEGACY.contains(&name.as_str()) {
            self.violation("legacy dispatch symbol", &[name]);
        }
    }

    fn check_path(&mut self, path: &[String]) {
        let resolved = self.canonical(path);
        let segments: Vec<_> = resolved.iter().map(String::as_str).collect();
        let from = layer(&self.module.name);
        let to = layer(&resolved);
        let root = segments.first().copied().unwrap_or_default();
        if segments.iter().any(|segment| LEGACY.contains(segment)) {
            self.violation("legacy dispatch symbol", &resolved);
        }
        if matches!(
            root,
            "ailura_standard" | "standard_domain" | "versioning" | "factory" | "ailura_factory"
        ) {
            self.violation("obsolete or foreign crate", &resolved);
        }
        if from == Layer::Core && (is_domain_crate(root) || root == "cli") {
            self.violation("Core cannot depend on the application workspace", &resolved);
        }

        let module_krate = self.module.name[0].as_str();
        let internal = is_domain_crate(root);
        let same_domain_crate = internal && root == module_krate;
        if is_domain_crate(module_krate) && internal && !same_domain_crate {
            self.violation("forbidden cross-module crate dependency", &resolved);
        }
        let external_boundary = matches!(
            root,
            "reqwest"
                | "tokio"
                | "toml_edit"
                | "tar"
                | "flate2"
                | "serde_yaml"
                | "serde_yaml_ng"
                | "ureq"
                | "hyper"
                | "inquire"
                | "dialoguer"
                | "crossterm"
                | "arboard"
                | "git2"
                | "libc"
                | "nix"
                | "windows"
                | "windows_sys"
        );
        let forbidden_edge = match from {
            Layer::Cli | Layer::Composition if !is_domain_crate(module_krate) => {
                internal
                    && !matches!(
                        segments.as_slice(),
                        ["standards"]
                            | ["standards", "register"]
                            | ["factory_daemon"]
                            | ["factory_daemon", "register"]
                    )
            }
            Layer::Domain => {
                internal && !matches!(to, Layer::Domain)
                    || matches!(
                        root,
                        "cli_core" | "clap" | "serde" | "serde_json" | "cli" | "thiserror_derive"
                    )
            }
            Layer::Application => {
                internal
                    && matches!(
                        to,
                        Layer::Commands | Layer::Infrastructure | Layer::Composition
                    )
                    || matches!(root, "cli_core" | "clap" | "cli" | "serde_json")
            }
            Layer::Commands => {
                internal && matches!(to, Layer::Infrastructure | Layer::Composition)
                    || root == "cli"
            }
            Layer::Infrastructure => {
                internal && matches!(to, Layer::Commands | Layer::Composition)
                    || matches!(root, "cli_core" | "cli")
            }
            Layer::Composition | Layer::StandardsRoot => root == "cli",
            Layer::Cli | Layer::Core => false,
        };
        if forbidden_edge {
            self.violation("forbidden layer dependency", &resolved);
        }

        if matches!(from, Layer::Domain | Layer::Application | Layer::Commands) {
            let std_effect = match segments.as_slice() {
                [
                    "std",
                    "io",
                    "stdin" | "stdout" | "stderr" | "Stdin" | "Stdout" | "Stderr",
                    ..,
                ] => true,
                ["std", "fs" | "env" | "net" | "process", ..] => true,
                ["std", "os", "unix", "net" | "fs", ..] => true,
                ["std", "time", "SystemTime" | "Instant", ..] if from == Layer::Domain => true,
                ["std", "thread" | "time", ..] if from == Layer::Domain => true,
                ["std", "path", "Path" | "PathBuf", operation, ..] => {
                    effectful_path_method(operation)
                }
                _ => false,
            };
            let direct_builtin = matches!(
                root,
                "print"
                    | "println"
                    | "eprint"
                    | "eprintln"
                    | "dbg"
                    | "include_str"
                    | "include_bytes"
            ) || (matches!(root, "std" | "core")
                && segments.get(1).is_some_and(|name| {
                    matches!(
                        *name,
                        "print"
                            | "println"
                            | "eprint"
                            | "eprintln"
                            | "dbg"
                            | "include_str"
                            | "include_bytes"
                    )
                }));
            let compile_time_env = matches!(root, "env" | "option_env")
                || matches!(segments.as_slice(), ["std" | "core", "env" | "option_env"]);
            if external_boundary || std_effect || direct_builtin || compile_time_env {
                self.violation("direct external effect or adapter", &resolved);
            }
        }
    }

    // Macro bodies are not part of syn's ordinary AST. Visit argument
    // expressions when available and recognize qualified token paths and nested
    // macro calls in DSLs such as matches! and json! without reading literals.
    fn macro_tokens(&mut self, tokens: TokenStream) {
        let tokens: Vec<_> = tokens.into_iter().collect();
        let mut index = 0;
        while index < tokens.len() {
            match &tokens[index] {
                TokenTree::Group(group) => self.macro_tokens(group.stream()),
                TokenTree::Ident(ident) => {
                    let mut full = vec![ident.to_string()];
                    let mut end = index + 1;
                    while matches!(tokens.get(end), Some(TokenTree::Punct(p)) if p.as_char() == ':')
                        && matches!(tokens.get(end + 1), Some(TokenTree::Punct(p)) if p.as_char() == ':')
                        && let Some(TokenTree::Ident(part)) = tokens.get(end + 2)
                    {
                        full.push(part.to_string());
                        end += 3;
                    }
                    if full.len() > 1
                        || matches!(tokens.get(end), Some(TokenTree::Punct(p)) if p.as_char() == '!')
                    {
                        self.check_path(&full);
                        index = end - 1;
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }
}

pub(super) fn effectful_path_method(name: &str) -> bool {
    matches!(
        name,
        "exists"
            | "try_exists"
            | "is_file"
            | "is_dir"
            | "is_symlink"
            | "metadata"
            | "symlink_metadata"
            | "canonicalize"
            | "read_dir"
            | "read_link"
    )
}

fn port_trait(name: &str) -> bool {
    name.ends_with("Port")
        || matches!(
            name,
            "SourceProvider"
                | "RepositoryCache"
                | "CacheStore"
                | "SnapshotReader"
                | "SourcesGateway"
                | "LabelCodec"
        )
}

fn item_attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(x) => &x.attrs,
        Item::Enum(x) => &x.attrs,
        Item::ExternCrate(x) => &x.attrs,
        Item::Fn(x) => &x.attrs,
        Item::ForeignMod(x) => &x.attrs,
        Item::Impl(x) => &x.attrs,
        Item::Macro(x) => &x.attrs,
        Item::Mod(x) => &x.attrs,
        Item::Static(x) => &x.attrs,
        Item::Struct(x) => &x.attrs,
        Item::Trait(x) => &x.attrs,
        Item::TraitAlias(x) => &x.attrs,
        Item::Type(x) => &x.attrs,
        Item::Union(x) => &x.attrs,
        Item::Use(x) => &x.attrs,
        _ => &[],
    }
}

impl<'ast> Visit<'ast> for Checks<'_> {
    // A visibility scope such as pub(crate) or pub(in crate::...) is not a dependency.
    fn visit_visibility(&mut self, _: &'ast syn::Visibility) {}

    fn visit_item(&mut self, item: &'ast Item) {
        if only_test(item_attributes(item)) {
            return;
        }
        match item {
            Item::Fn(item) => self.check_ident(&item.sig.ident),
            Item::Enum(item) => self.check_ident(&item.ident),
            Item::Struct(item) => self.check_ident(&item.ident),
            Item::Type(item) => self.check_ident(&item.ident),
            Item::Trait(item) => self.check_ident(&item.ident),
            _ => {}
        }
        visit::visit_item(self, item);
    }

    fn visit_block(&mut self, block: &'ast syn::Block) {
        // Rust block items are in scope throughout the block, not just after
        // their declaration. Restore parent imports on the way out.
        let previous = self.aliases.clone();
        collect_bindings(
            block.stmts.iter().filter_map(|stmt| {
                if let syn::Stmt::Item(item) = stmt {
                    Some(item)
                } else {
                    None
                }
            }),
            &self.module.name,
            &mut self.aliases,
        );
        visit::visit_block(self, block);
        self.aliases = previous;
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        use_paths(&item.tree, &mut Vec::new(), &mut |path, name| {
            self.check_path(&path);
            if let Some(name) = name
                && LEGACY.contains(&name.as_str())
            {
                self.violation("legacy dispatch symbol", &[name]);
            }
        });
    }

    fn visit_item_extern_crate(&mut self, item: &'ast syn::ItemExternCrate) {
        self.check_path(&[item.ident.to_string()]);
        visit::visit_item_extern_crate(self, item);
    }

    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.check_path(&strings(path));
        visit::visit_path(self, path);
    }

    fn visit_attribute(&mut self, attribute: &'ast Attribute) {
        if attribute.path().is_ident("derive") {
            if let Ok(paths) = attribute.parse_args_with(
                syn::punctuated::Punctuated::<syn::Path, syn::Token![,]>::parse_terminated,
            ) {
                for path in paths {
                    self.check_path(&strings(&path));
                }
            }
        } else {
            visit::visit_attribute(self, attribute);
        }
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let path = strings(&mac.path);
        self.check_path(&path);
        let resolved = self.canonical(&path);
        if resolved.last().is_some_and(|name| name == "include") {
            self.violation("include! bypasses the source module graph", &resolved);
        }
        self.macro_tokens(mac.tokens.clone());
        use syn::parse::Parser;
        if let Ok(args) = syn::punctuated::Punctuated::<Expr, syn::Token![,]>::parse_terminated
            .parse2(mac.tokens.clone())
        {
            for argument in &args {
                self.visit_expr(argument);
            }
        }
    }

    fn visit_impl_item(&mut self, item: &'ast ImplItem) {
        if let ImplItem::Fn(function) = item {
            if only_test(&function.attrs) {
                return;
            }
            self.check_ident(&function.sig.ident);
        }
        visit::visit_impl_item(self, item);
    }

    fn visit_trait_item(&mut self, item: &'ast TraitItem) {
        if let TraitItem::Fn(function) = item {
            if only_test(&function.attrs) {
                return;
            }
            self.check_ident(&function.sig.ident);
        }
        visit::visit_trait_item(self, item);
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        let module_krate = self.module.name[0].as_str();
        if is_domain_crate(module_krate) && port_trait(&item.ident.to_string()) {
            let mut name = self.module.name.clone();
            name.push(item.ident.to_string());
            if layer(&self.module.name) == Layer::Application {
                self.declarations.insert(name);
            } else {
                self.violation("outbound port must be declared by application", &name);
            }
        }
        visit::visit_item_trait(self, item);
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        if let Some((_, path, _)) = &item.trait_ {
            let name = self.canonical(&strings(path));
            let module_krate = self.module.name[0].as_str();
            if is_domain_crate(module_krate)
                && name
                    .first()
                    .is_some_and(|part| is_domain_crate(part) && part == module_krate)
                && name.last().is_some_and(|part| port_trait(part))
            {
                if layer(&self.module.name) == Layer::Infrastructure
                    && layer(&name) == Layer::Application
                {
                    self.implementations.insert(name);
                } else {
                    self.violation(
                        "outbound ports must be implemented by infrastructure",
                        &name,
                    );
                }
            }
        }
        visit::visit_item_impl(self, item);
    }

    fn visit_expr_field(&mut self, expr: &'ast syn::ExprField) {
        if let Member::Named(name) = &expr.member
            && matches!(layer(&self.module.name), Layer::Domain | Layer::Application)
            && matches!(name.to_string().as_str(), "stdout" | "stderr" | "prompter")
        {
            self.violation("terminal access in inner layer", &[name.to_string()]);
        }
        visit::visit_expr_field(self, expr);
    }

    fn visit_expr_method_call(&mut self, expr: &'ast syn::ExprMethodCall) {
        self.check_ident(&expr.method);
        let method = expr.method.to_string();
        let from = layer(&self.module.name);
        if matches!(from, Layer::Domain | Layer::Application)
            && matches!(
                method.as_str(),
                "prompt" | "prompt_skippable" | "interact" | "is_terminal"
            )
        {
            self.violation(
                "prompt or terminal effect in inner layer",
                std::slice::from_ref(&method),
            );
        }
        if matches!(from, Layer::Domain | Layer::Application | Layer::Commands)
            && effectful_path_method(&method)
            && (method != "is_dir" || self.looks_like_path(&expr.receiver))
        {
            self.violation("direct filesystem query", &[method]);
        }
        visit::visit_expr_method_call(self, expr);
    }
}

impl Checks<'_> {
    fn looks_like_path(&self, receiver: &Expr) -> bool {
        match receiver {
            Expr::Call(call) => matches!(call.func.as_ref(), Expr::Path(path)
                if self.canonical(&strings(&path.path)).starts_with(&["std".into(), "path".into()])),
            Expr::MethodCall(call) => matches!(
                call.method.to_string().as_str(),
                "as_path" | "to_path_buf" | "join"
            ),
            Expr::Paren(expr) => self.looks_like_path(&expr.expr),
            Expr::Reference(expr) => self.looks_like_path(&expr.expr),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn module(name: &str, source: &str) -> Module {
        Module {
            file: PathBuf::from(format!("{}.rs", name.replace("::", "/"))),
            name: name.split("::").map(str::to_owned).collect(),
            items: syn::parse_file(source)
                .expect("valid negative fixture source")
                .items,
        }
    }

    #[test]
    fn detects_forbidden_dependencies_effects_and_legacy_symbols() {
        let fixtures = [
            (
                "standards::domain::sample",
                "use crate::application::Thing;",
                "standards::application::Thing",
            ),
            (
                "standards::domain::sample",
                "use super::super::infrastructure::Fs;",
                "standards::infrastructure::Fs",
            ),
            (
                "standards::domain::sample",
                "use super::super::commands::Adapter;",
                "commands::Adapter",
            ),
            (
                "standards::domain::sample",
                "type Format = cli_core::OutputFormat;",
                "cli_core::OutputFormat",
            ),
            (
                "standards::application::sample",
                "use crate::commands::{self as cmds, SomeArg};",
                "standards::commands",
            ),
            (
                "standards::application::sample",
                "fn run() { let _ = crate::infrastructure::remote::fetch(); }",
                "standards::infrastructure::remote::fetch",
            ),
            (
                "standards::application::sample",
                "extern crate cli_core as runtime;",
                "cli_core",
            ),
            (
                "standards::application::sample",
                "type Args = clap::ArgMatches;",
                "clap::ArgMatches",
            ),
            (
                "standards::commands::sample",
                "use crate::infrastructure::*;",
                "standards::infrastructure",
            ),
            (
                "standards::infrastructure::sample",
                "use crate::commands::Show;",
                "standards::commands::Show",
            ),
            (
                "standards::infrastructure::sample",
                "use cli_core::Registry;",
                "cli_core::Registry",
            ),
            (
                "standards::infrastructure::sample",
                "use cli::registry;",
                "cli::registry",
            ),
            (
                "standards::bootstrap",
                "use cli::registry;",
                "cli::registry",
            ),
            (
                "cli::bootstrap",
                "use standards::application::Thing;",
                "standards::application::Thing",
            ),
            (
                "cli_core::registry",
                "use standards::bootstrap;",
                "standards::bootstrap",
            ),
            (
                "standards::application::sample",
                "use std::{fs as disk}; fn read() { let _ = disk::read_dir(\".\"); }",
                "std::fs::read_dir",
            ),
            (
                "standards::commands::sample",
                "fn leak() { std::net::TcpStream::connect(\"localhost:2\"); }",
                "std::net::TcpStream::connect",
            ),
            (
                "standards::domain::sample",
                "fn cwd() { let _ = std::env::current_dir(); }",
                "std::env::current_dir",
            ),
            (
                "standards::application::sample",
                "fn terminate() { std::process::exit(1); }",
                "std::process::exit",
            ),
            (
                "standards::application::sample",
                "fn print_now() { use std::io::stdout as out; let _ = out(); }",
                "std::io::stdout",
            ),
            (
                "standards::domain::sample",
                "fn print_now() { std::eprintln!(\"error\"); }",
                "std::eprintln",
            ),
            (
                "standards::application::sample",
                "fn prompt_some(ui: Fake) { ui.prompt(); }",
                "prompt or terminal effect",
            ),
            (
                "standards::application::sample",
                "fn render(ctx: Fake) { writeln!(ctx.stdout, \"no\"); }",
                "terminal access in inner layer",
            ),
            (
                "standards::domain::sample",
                "fn now() { std::time::SystemTime::now(); }",
                "std::time::SystemTime::now",
            ),
            (
                "standards::commands::sample",
                "fn read() { std::path::Path::new(\"x\").is_dir(); }",
                "direct filesystem query",
            ),
            (
                "standards::application::sample",
                "fn network() { let _ = reqwest::blocking::get(\"https://example.test\"); }",
                "reqwest",
            ),
            (
                "standards::application::sample",
                "fn embedded() { vec![std::net::TcpListener::bind(\"localhost:2\")]; }",
                "std::net::TcpListener::bind",
            ),
            (
                "cli_core::registry",
                "fn register_raw() {}",
                "legacy dispatch symbol",
            ),
            (
                "cli_core::registry",
                "fn apply() { engine.register_raw(); }",
                "legacy dispatch symbol",
            ),
            (
                "standards::application::sample",
                "struct RunContext;",
                "legacy dispatch symbol",
            ),
            (
                "standards::domain::sample",
                "include!(\"hidden.rs\");",
                "include! bypasses",
            ),
            (
                "standards::infrastructure::sample",
                "trait SourcePort {}",
                "outbound port must be declared by application",
            ),
            (
                "standards::commands::sample",
                "impl crate::application::ports::SourcePort for Adapter {}",
                "outbound ports must be implemented by infrastructure",
            ),
            (
                "standards::application::sample",
                "trait SourcePort {}",
                "no adapter implements",
            ),
        ];
        for (name, source, expected) in fixtures {
            let issues = validate(&[module(name, source)]);
            assert!(
                issues.iter().any(|issue| issue.contains(expected)),
                "{name}: {source}\nexpected {expected}; got {issues:?}"
            );
        }
    }

    #[test]
    fn resolves_cross_module_reexports_and_associated_paths() {
        let issues = validate(&[
            module("standards", "pub use crate::infrastructure as facade;"),
            module(
                "standards::application::sample",
                "type Hidden = crate::facade::Fs;",
            ),
            module(
                "standards::application::deeper::sample",
                "type Hidden = super::super::super::facade::Fs;",
            ),
        ]);
        assert_eq!(
            issues
                .iter()
                .filter(|issue| issue.contains("standards::infrastructure::Fs"))
                .count(),
            2
        );
    }

    #[test]
    fn only_exempts_real_test_code_and_allows_ports_without_effects() {
        let issues = validate(&[
            module(
                "standards::application::ports",
                "pub trait SnapshotReader {}",
            ),
            module(
                "standards::infrastructure::files",
                "use crate::application::ports::SnapshotReader as Reader; impl Reader for Snapshot {}",
            ),
            module(
                "standards::application::sample",
                r#"use crate::application::ports::SnapshotReader;
                   fn run(snapshot: &dyn SnapshotReader, path: &std::path::Path) {
                      let path = path.join("candidate");
                      snapshot.is_dir(path);
                      let _ = "std::fs::read fake, RawCommand";
                   }
                   #[cfg(all(test, unix))]
                   fn fake() { std::fs::read("fixture"); }
                   #[cfg(not(not(test)))]
                   fn fake2() { println!("fixture"); }
                   #[test]
                   fn test_fixture() { std::env::temp_dir(); }
                   #[cfg(any(test, feature = "live"))]
                   fn production_with_feature() { std::process::exit(1); }
                "#,
            ),
        ]);
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].contains("std::process::exit"), "{issues:?}");
    }
}
