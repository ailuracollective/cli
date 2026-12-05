# ailura

Workspace for the `ailura` CLI (`ailura` / `alu` binaries).

## Workspace

- `crates/cli`: composition and the equivalent `ailura` and `alu` binaries.
- `crates/cli-core`: shared, typed command runtime; no workspace dependencies.
- `crates/standards`: Standards command adapters, use cases, domain, and infrastructure.

Standards is enabled by default. With `--no-default-features`, both binaries
retain the root `version` command without installing the Standards group.
See [the architecture](docs/architecture/README.md) and the
[migration record](docs/architecture/migration.md). The [conformance guide](crates/cli/docs/conformance.md) lists all commands and flags and explains what CI checks.

## Build and test

```bash
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
cargo test --locked -p cli --no-default-features
```

## Git hooks

`crates/tools` is an independent development package, excluded from the
application workspace. On a fresh clone, use the following command to install
the hooks via `husky-rs` and run their tests. When using a custom
`CARGO_TARGET_DIR`, keep it inside the clone for automatic hook installation:

```bash
rustup component add rustfmt
cargo test --locked --manifest-path crates/tools/Cargo.toml
```

The pre-commit hook checks only staged Rust file contents, without rewriting
or staging files. The commit-msg hook uses `commitlint-rs` and
`.commitlintrc.yml`. Both hooks use the tools manifest directly, and CI
runs the hook package separately from the application workspace.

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
