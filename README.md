# ailura

Workspace for the `ailura` CLI (`ailura` / `alu` binaries).

## Crates

- `crates/cli` — binary entry points (`ailura`, `alu`).
- `crates/core` — shared CLI core (`cli_core`).
- `crates/standards` — the `standards` command group.

## Build

```bash
cargo build
cargo test
cargo clippy
cargo fmt --check
```

## Git Hooks

Git hooks are managed by `husky-rs` through the dedicated `tools` crate. The
`pre-commit` hook uses `rustfmt` to check only added or modified Rust files
as staged in Git. It does not format files, stage changes, or run the workspace
tests. CI still runs workspace formatting, Clippy, and tests. Install the
formatter with `rustup component add rustfmt` if it is not already available.
Hooks are installed automatically when `cargo test` builds the tools crate's
development dependencies.

The `commit-msg` hook runs the `commitlint-hook` binary in the `tools` crate,
which uses `commitlint-rs` to check Conventional Commit types against
`.commitlintrc.yml`. Cargo builds only that tool package on first use; no
global installation or dependency in the CLI crate is required.

## Standards CLI

`ailura standards` manages adoption of Ailura standards in a repository.

### Commands

- `standards init` — adopt standards using declarative `.ailura/standards/manifest.toml` and generate applicable artifacts (including consolidated `.github/labels.yml`).
- `standards update` — update an existing adoption while preserving local configuration and authorized deviations.
- `standards lock` — finalize the adoption after required adaptations are completed, writing `.ailura/standards/manifest.lock`.
- `standards sync` — synchronize remote GitHub labels exclusively from the repository's final `.github/labels.yml`.
- `standards list` / `standards show` — inspect artifacts from the selected standards revision (updated layout).
- `standards versions` — list/download versions; exposes immutable revision information.

### Declarative files

- `.ailura/standards/manifest.toml` — desired adoption configuration.
- `.ailura/standards/manifest.lock` — minimal completed-adoption record (schema version, resolved source version when applicable, immutable commit revision, installed module identifiers).
- `.ailura/standards/overrides.toml` — authorized local deviations/extensions.
- `.github/labels.yml` — generated consolidated label manifest (local composition only; `sync` pushes it remotely).

Legacy `.alu.standards.toml` / `ailura.standards.toml` and `.github/standards.local.yml` are migrated without losing repository-specific decisions.
