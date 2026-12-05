# CLI migration record (#25)

## Workspace graph

Before this cleanup, the root workspace included `cli`, `cli-core`,
`standards`, `standard-domain`, and `tools`. Standards used both Core
and `standard-domain`; that second crate also depended on Core for its old
execution context. `versioning` and `core` had already been removed or renamed
by earlier migrations.

The root workspace now contains exactly three packages:

```text
cli ───────────────────────────► cli-core
 └── standards (optional) ─────► cli-core
```

The hook tooling retains its own manifest and lockfile, with no edges into
the root workspace. CI verifies it separately. On a fresh clone,
`cargo test --locked --manifest-path crates/tools/Cargo.toml` installs both Git hooks.

## Removed internals

| Former path or interface | Final owner or treatment |
| --- | --- |
| `standard-domain` and its model/codec re-export facades | Pure models in `standards::domain`; TOML/YAML and persisted-record migration in `standards::infrastructure`; orchestration in `standards::application` |
| `standards::cli` legacy command enum, `run`, `execute`, and `RunContext` | Standards bootstrap registers only typed commands; tests exercise the registered parser instead of the removed alternate parser |
| Core raw registration and dispatch | `Command` and `PlannedCommand` in the same registry and runtime |
| Manually emitted error escape hatch | The runtime renders structured failure and applied-with-handoff-failure details once, preserving exit status, JSON, and human diagnostics |
| `commands/shared` | Adoption adapter, source-argument module, and Standards error mapping under their actual owners |
| Sync `action` and `ext` modules | Dedicated plan display, target parsing and application-owned sync/apply with ports |
| Duplicate source models/resolvers and version-policy passthrough | A single source type and port-based acquisition path; version selection policy in `domain::version_policy` |

## Behavior and verification

The root `version` and seven Standards commands use the typed runtime.
Both binaries and the optional Standards feature remain supported. This
change preserves CLI flags, aliases, structured errors, output and exit
codes, dry-run behavior, confirmation and deletion safeguards, and persisted
data migrations. It does not add conformance gates from #13.

Run `cargo metadata --no-deps --format-version=1` for the workspace graph,
then the workspace and hook verification commands in the README.

## D1 follow-up: Factory daemon boundary (#41)

The root workspace now contains four packages:

```text
cli ───────────────────────────────► cli-core
 ├── standards (optional) ─────────► cli-core
 └── factory-daemon (optional) ────► cli-core
```

`factory-daemon` is an opt-in domain module behind the CLI `factory` feature.
The default feature set remains unchanged and no factory command or listener is
exposed yet. The crate keeps GitHub delivery intake under
`infrastructure::github_events` and Linux service management under separate
`infrastructure::linux_service` infrastructure. The CLI composition root
registers the module only; it does not handle requests.
