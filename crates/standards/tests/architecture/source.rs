use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use syn::punctuated::Punctuated;
use syn::{Attribute, Item, Meta, Token};

#[path = "policy.rs"]
mod policy;

type Names = Vec<String>;

struct Module {
    file: PathBuf,
    name: Names,
    items: Vec<Item>,
}

pub(super) fn validate(root: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut failures = Vec::new();
    let mut modules = Vec::new();
    for krate in ["cli", "cli-core", "standards", "factory-daemon"] {
        let src = root.join("crates").join(krate).join("src");
        let mut scanner = ModuleGraph {
            root,
            seen: BTreeSet::new(),
            failures: &mut failures,
            modules: &mut modules,
        };
        scanner.load(
            src.join("lib.rs"),
            src.clone(),
            vec![krate.replace('-', "_")],
            false,
        )?;
        if krate == "cli" {
            for bin in ["ailura", "alu"] {
                scanner.load(
                    src.join("bin").join(format!("{bin}.rs")),
                    src.join("bin"),
                    vec![format!("bin_{bin}")],
                    false,
                )?;
            }
        }
        scanner.check_orphans(&src)?;
    }
    failures.extend(policy::validate(&modules));
    Ok(failures)
}

struct ModuleGraph<'a> {
    root: &'a Path,
    seen: BTreeSet<PathBuf>,
    failures: &'a mut Vec<String>,
    modules: &'a mut Vec<Module>,
}

impl ModuleGraph<'_> {
    fn load(
        &mut self,
        file: PathBuf,
        child_dir: PathBuf,
        name: Names,
        test_only: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        if !self.seen.insert(file.clone()) {
            return Ok(());
        }
        let parsed = syn::parse_file(&fs::read_to_string(&file)?)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let test_only = test_only || only_test(&parsed.attrs);
        let relative = file.strip_prefix(self.root)?.to_owned();
        if parsed.items.is_empty() {
            self.failures
                .push(format!("{}: empty module", relative.display()));
        }
        if file.file_name().is_some_and(|file| file == "mod.rs")
            && !parsed
                .items
                .iter()
                .any(|item| matches!(item, Item::Mod(module) if !only_test(&module.attrs)))
        {
            self.failures.push(format!(
                "{}: leaf mod.rs; use a sibling .rs file",
                relative.display()
            ));
        }
        self.collect(parsed.items, &relative, &child_dir, name, test_only)
    }

    fn collect(
        &mut self,
        items: Vec<Item>,
        file: &Path,
        child_dir: &Path,
        name: Names,
        test_only: bool,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let mut declarations = Vec::new();
        for item in items {
            let Item::Mod(mut module) = item else {
                declarations.push(item);
                continue;
            };
            let child = module.ident.to_string();
            let mut child_name = name.clone();
            child_name.push(child.clone());
            let child_test = test_only || only_test(&module.attrs);
            if !child_test
                && (matches!(
                    child.as_str(),
                    "shared" | "ext" | "action" | "utils" | "helpers" | "common"
                ) || name == ["standards"]
                    && matches!(child.as_str(), "cli" | "legacy" | "runtime")
                    || name[0] == "cli_core" && matches!(child.as_str(), "standards" | "legacy"))
            {
                self.failures.push(format!(
                    "{}: forbidden module {}",
                    file.display(),
                    child_name.join("::")
                ));
            }
            if module
                .attrs
                .iter()
                .any(|attr| has_path_override(&attr.meta))
            {
                self.failures.push(format!(
                    "{}: {} uses a noncanonical #[path] override",
                    file.display(),
                    child_name.join("::")
                ));
                continue;
            }
            let subdir = child_dir.join(&child);
            if let Some((_, contents)) = module.content.take() {
                self.collect(contents, file, &subdir, child_name, child_test)?;
                continue;
            }
            let flat = child_dir.join(format!("{child}.rs"));
            let nested = subdir.join("mod.rs");
            match (flat.is_file(), nested.is_file()) {
                (true, true) => {
                    self.failures.push(format!(
                        "{}: duplicate files for {}",
                        file.display(),
                        child_name.join("::")
                    ));
                    self.load(flat, subdir.clone(), child_name.clone(), child_test)?;
                    self.load(nested, subdir, child_name, child_test)?;
                }
                (true, false) => self.load(flat, subdir, child_name, child_test)?,
                (false, true) => self.load(nested, subdir, child_name, child_test)?,
                (false, false) => self.failures.push(format!(
                    "{}: no canonical source file for {}",
                    file.display(),
                    child_name.join("::")
                )),
            }
        }
        if !test_only {
            self.modules.push(Module {
                file: file.to_owned(),
                name,
                items: declarations,
            });
        }
        Ok(())
    }

    fn check_orphans(&mut self, dir: &Path) -> io::Result<()> {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let path = entry.path();
            let kind = entry.file_type()?;
            if kind.is_dir() {
                self.check_orphans(&path)?;
            } else if path.extension().is_some_and(|extension| extension == "rs")
                && !self.seen.contains(&path)
            {
                self.failures.push(format!(
                    "{}: orphan Rust file outside the declared module graph",
                    path.strip_prefix(self.root).unwrap_or(&path).display()
                ));
            }
        }
        Ok(())
    }
}

fn meta_items(meta: &syn::MetaList) -> Option<Punctuated<Meta, Token![,]>> {
    meta.parse_args_with(Punctuated::parse_terminated).ok()
}

fn has_path_override(meta: &Meta) -> bool {
    meta.path().is_ident("path")
        || matches!(meta, Meta::List(list) if list.path.is_ident("cfg_attr")
            && meta_items(list).is_some_and(|items| items.iter().skip(1).any(has_path_override)))
}

/// An item is test-only if it cannot exist with `cfg(test)` false, regardless
/// of other feature/target flags. Do not skip `cfg(any(test, feature = ...))`.
pub(super) fn only_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        if attr.path().is_ident("test") {
            return true;
        }
        match &attr.meta {
            Meta::List(list) if list.path.is_ident("cfg") => list
                .parse_args::<Meta>()
                .is_ok_and(|meta| !possibilities(&meta).1),
            _ => false,
        }
    })
}

// (can be false, can be true) with cfg(test)=false. Unknown atoms stay
// conservative; correlated atoms cannot cause production code to be skipped.
fn possibilities(meta: &Meta) -> (bool, bool) {
    match meta {
        Meta::Path(path) if path.is_ident("test") => (true, false),
        Meta::List(list) => {
            let Some(items) = meta_items(list) else {
                return (true, true);
            };
            if list.path.is_ident("not") && items.len() == 1 {
                let (no, yes) = possibilities(&items[0]);
                (yes, no)
            } else if list.path.is_ident("all") {
                (
                    items.iter().any(|it| possibilities(it).0),
                    items.iter().all(|it| possibilities(it).1),
                )
            } else if list.path.is_ident("any") {
                (
                    items.iter().all(|it| possibilities(it).0),
                    items.iter().any(|it| possibilities(it).1),
                )
            } else {
                (true, true)
            }
        }
        _ => (true, true),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    #[test]
    fn orphan_duplicate_legacy_and_noncanonical_module_fixtures_fail() {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let root = std::env::temp_dir().join(format!(
            "ailura-architecture-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        struct Cleanup(PathBuf);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }
        let _cleanup = Cleanup(root.clone());
        for (file, source) in [
            ("cli/src/lib.rs", "pub fn run() {}"),
            ("cli/src/bin/ailura.rs", "fn main() {}"),
            ("cli/src/bin/alu.rs", "fn main() {}"),
            ("cli-core/src/lib.rs", "pub struct Registry;"),
            (
                "factory-daemon/src/lib.rs",
                "mod bootstrap; pub mod commands; pub mod domain; pub mod application; pub mod infrastructure; pub use bootstrap::register;",
            ),
            ("factory-daemon/src/bootstrap.rs", "pub fn register() {}"),
            ("factory-daemon/src/commands.rs", "pub fn placeholder() {}"),
            ("factory-daemon/src/domain.rs", "pub fn placeholder() {}"),
            (
                "factory-daemon/src/application.rs",
                "pub fn placeholder() {}",
            ),
            (
                "factory-daemon/src/infrastructure/mod.rs",
                "pub mod github_events; pub mod linux_service;",
            ),
            (
                "factory-daemon/src/infrastructure/github_events.rs",
                "pub fn placeholder() {}",
            ),
            (
                "factory-daemon/src/infrastructure/linux_service.rs",
                "pub fn placeholder() {}",
            ),
            (
                "standards/src/lib.rs",
                "mod cli; mod domain; #[cfg_attr(feature = \"alternate\", path = \"elsewhere.rs\")] mod bypass;",
            ),
            ("standards/src/cli.rs", "pub fn run() {}"),
            ("standards/src/orphan.rs", "pub fn hidden_dispatch() {}"),
            ("standards/src/domain.rs", "pub fn value() {}"),
            ("standards/src/domain/mod.rs", "pub fn another() {}"),
        ] {
            let path = root.join("crates").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, source).unwrap();
        }
        let violations = validate(&root).unwrap().join("\n");
        for expected in [
            "forbidden module standards::cli",
            "orphan.rs: orphan",
            "duplicate files for standards::domain",
            "leaf mod.rs",
            "noncanonical #[path]",
        ] {
            assert!(
                violations.contains(expected),
                "missing {expected}:\n{violations}"
            );
        }
    }
}
