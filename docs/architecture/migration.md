# Architecture migration map

This document maps the current production tree to the target contract in
`docs/architecture/README.md` (issue #20). It is normative for migration tasks
#21-#25 and informs #11/#12/#13.

## Rules

- Every current production Rust file is mapped to a target owner or deletion.
- "Temporary bridge" means code allowed only during staged migration; every
  bridge has an owner and a removal task. No bridge survives #25.
- "Move" does not mean "complete". A file moved without boundary enforcement is
  not migrated.
- Final workspace members are exactly `crates/cli`, `crates/cli-core`,
  `crates/standards`. `crates/core` and any `crates/versioning` crate are absent
  in the final state.

## Stages

| Stage | Task | Outcome | Bridges allowed |
| --- | --- | --- | --- |
| S0 | #20 | Contract committed (this document). No production code change. | none |
| S1 | #21 | `cli-core` crate exists with generic contracts/registry/input/execution/output/interaction/adapters/error. CLI composes it. `crates/core` may remain only as a temporary shim if needed by dependent tasks. | `crates/core` re-export shim -> removed by #25 |
| S2 | #22 | Pure standards domain extracted (`domain/*`), no IO/CLI/framework deps. Existing modules may delegate to new domain types. | old `standard/*` modules delegating to `domain/*` -> removed by #24/#25 |
| S3 | #23 | Infrastructure adapters extracted (`infrastructure/*`) and repository acquisition moved out of mixed modules. | old `version/*` and remote/local mixed code -> removed by #24/#25 |
| S4 | #24 | Application use cases and thin command adapters wired through ports. `standards` bootstrap composes infrastructure. | `standard/engine.rs` compatibility wiring -> removed by #25 |
| S5 | #11/#12 | Init/Update/Lock/Sync migrated to planned command/use-case path with preserved behavior. | command-local legacy prompt/confirm code -> removed by #25 |
| S6 | #25 | Remove obsolete crates, shims, dead modules, old paths, and legacy conversions. Final layout only. | none |
| S7 | #13 | CI enforces boundaries, registry/contract conformance, and tests. | none |

Temporary bridges (all removed by #25 unless noted):

| Bridge | Purpose | Introduced by | Removed by | Final forbidden path |
| --- | --- | --- | --- | --- |
| `crates/core` package shim re-exporting `cli-core` | keep workspace compiling while imports move | #21 | #25 | `crates/core/*` |
| `standards::standard::engine` delegating to application use cases | preserve init/update behavior during extraction | #22/#24 | #25 | `crates/standards/src/standard/engine.rs` |
| `standards::commands::*` calling legacy mixed helpers | keep command behavior while ports land | #24/#11/#12 | #25 | direct infra calls from `commands/*` |
| compatibility alias re-exports in `standards::lib` | staged public API moves | #22-#24 | #25 | re-exports of removed internal modules/paths |

## Current production file map

Legend: "Target" is the final owner/path. "Action" is the migration action.

### Workspace / crate manifests

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `Cargo.toml` (workspace) | modify | `Cargo.toml` | #21/#25 | members become `crates/cli`, `crates/cli-core`, `crates/standards`; remove `crates/core` member; rename dependency key `core` -> `cli-core` (`ailura_core` lib name may remain or be renamed consistently; final import path must be unambiguous). |
| `crates/cli/Cargo.toml` | modify | `crates/cli/Cargo.toml` | #21/#25 | depend on `cli-core`; optional `standards` feature remains; no direct prompt/http/fs deps added. |
| `crates/core/Cargo.toml` | replace/remove | `crates/cli-core/Cargo.toml` (S1), then delete `crates/core/Cargo.toml` (S6) | #21, #25 | package renamed to `cli-core`; lib name decided once (`ailura_core` or `ailura_cli_core`) but must not shadow Rust `core`. |
| `crates/standards/Cargo.toml` | modify | `crates/standards/Cargo.toml` | #21/#23/#24 | depend on `cli-core`; keep concrete infra deps (`reqwest`, `tokio`, `toml_edit`, `flate2`, `tar`, serde). Domain/application code must not use them directly (enforced by #13). |

### CLI crate

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/cli/src/bin/ailura.rs` | keep/move | `crates/cli/src/bin/ailura.rs` | #21 | remains a thin entrypoint calling `cli::run()`. |
| `crates/cli/src/bin/alu.rs` | keep/move | `crates/cli/src/bin/alu.rs` | #21 | remains a thin entrypoint calling `cli::run()`. |
| `crates/cli/src/lib.rs` | split | `crates/cli/src/lib.rs`, `crates/cli/src/bootstrap.rs`, `crates/cli/src/commands/mod.rs` (or small composition modules) | #21/#24 | `lib.rs` keeps run surface; `bootstrap.rs` owns registry composition; standards registration wiring moves behind feature-gated composition module. No per-command business input ownership. |

### Core crate (`crates/core`, current) -> `crates/cli-core` (target)

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/core/src/lib.rs` | split/replace | `crates/cli-core/src/lib.rs` + module roots (`command/`, `registry/`, `input/`, `execution/`, `output/`, `interaction/`, `adapters/`, `error.rs`) | #21 | remove builtin greet registration; expose explicit composition/runtime APIs only. |
| `crates/core/src/command.rs` | split | `crates/cli-core/src/command/mod.rs`, `cli-core/src/registry/mod.rs`, `cli-core/src/execution/mod.rs`, `cli-core/src/error.rs` | #21 | currently mixes metadata, context, errors, registry, dispatch, rendering. Split by responsibility; keep typed contracts. |
| `crates/core/src/args.rs` | move/split | `crates/cli-core/src/input/{mod,schema,resolve,validate}.rs` (leaf names may vary) | #21 | preserve field/provenance/resolution semantics; remove generic-bucket naming. |
| `crates/core/src/output.rs` | move/split | `crates/cli-core/src/output/{mod,format,json,raw}.rs` | #21 | owns JSON envelope/raw helpers/format type; no command-specific knowledge. |
| `crates/core/src/planned.rs` | move/split | `crates/cli-core/src/command/planned.rs` and/or `cli-core/src/execution/planned.rs` | #21 | keep single planned pipeline (prepare/authorize/apply/simulate/render). |
| `crates/core/src/prompt.rs` | split | `crates/cli-core/src/interaction/{mod,mode}.rs` and `crates/cli-core/src/adapters/prompt_inquire.rs` | #21 | trait/mode/errors stay in interaction; `InquirePrompter`/TTY concrete adapter moves to adapters. |
| `crates/core/src/commands/mod.rs` | delete | none | #25 | Core must not own functional command modules. |
| `crates/core/src/commands/greet.rs` | delete | none | #25 (after #21 removes references) | `greet` is explicitly removed by #5; replaced by `version`. |

### Standards crate - top level / command adapters

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/standards/src/lib.rs` | split | `crates/standards/src/lib.rs`, `crates/standards/src/bootstrap.rs`, `crates/standards/src/error.rs` | #24/#25 | lib exports composition/public contract only; bootstrap wires infra+use cases+commands; error taxonomy mapped from domain/application/infrastructure. |
| `crates/standards/src/cli.rs` | split/move | `crates/standards/src/commands/mod.rs`, `crates/standards/src/commands/{list,show,versions,init,update,lock,sync}.rs` (or equivalent leaf layout) | #24/#11/#12 | keep Clap surface and alias/format support; move request/intent types to application/command boundary as appropriate; no runtime orchestration logic. |
| `crates/standards/src/commands/mod.rs` | replace | `crates/standards/src/commands/mod.rs` | #24 | becomes thin adapter module index; no composition of concrete transport/store. |
| `crates/standards/src/commands/artifacts.rs` | move/split | `crates/standards/src/commands/artifacts.rs` (adapter) + `application/inspection.rs` + `application/ports/*` | #24 | remove direct compose/resolve/render coupling from adapter; keep JSON/raw behavior. |
| `crates/standards/src/commands/versions.rs` | move/split | `crates/standards/src/commands/versions.rs` + `application/sources.rs` | #24 | download/list/refresh flow becomes use case over ports. |
| `crates/standards/src/commands/init.rs` | move/split | `crates/standards/src/commands/init.rs` + `application/adoption/mod.rs` | #11/#24 | thin adapter; preserves init behavior and JSON/human output. |
| `crates/standards/src/commands/init/schema.rs` | move | `crates/standards/src/commands/init/schema.rs` (or `commands/init/args.rs`) | #11 | CLI arg schema only. |
| `crates/standards/src/commands/init/flags.rs` | move/split | `crates/standards/src/commands/init/flags.rs` and/or `application/adoption/request.rs` | #11 | explicit flag folding stays adapter/application boundary; domain validation in domain. |
| `crates/standards/src/commands/init/prompt.rs` | split | `crates/standards/src/commands/init/prompt.rs` (adapter using Core interaction) + domain/application validation | #11/#24 | no direct `inquire` types except through Core adapter contracts. |
| `crates/standards/src/commands/init/owners.rs` | move | `crates/standards/src/domain/adoption/owners.rs` (validation) + thin command mapping | #22/#11 | owner parsing/validation is domain. |
| `crates/standards/src/commands/init/handoff.rs` | move/split | `crates/standards/src/application/adoption/handoff.rs` + `infrastructure/templates/handoff.rs` (if file/clipboard) | #24/#11 | side effects behind ports; command decides when to emit. |
| `crates/standards/src/commands/update.rs` | move/split | `crates/standards/src/commands/update.rs` + `application/adoption/mod.rs` | #11/#24 | shared adoption flow with init through application service, not command duplication. |
| `crates/standards/src/commands/lock.rs` | move/split | `crates/standards/src/commands/lock.rs` + `application/locking.rs` | #12/#24 | lock workflow/use-case owns pending checks and lock write via ports. |
| `crates/standards/src/commands/sync.rs` | move/split | `crates/standards/src/commands/sync.rs` + `application/synchronization.rs` | #12/#24 | adapter only; no direct GitHub/local file orchestration. |
| `crates/standards/src/commands/sync/schema.rs` | move | `crates/standards/src/commands/sync/schema.rs` | #12 | CLI arg schema only. |
| `crates/standards/src/commands/sync/confirm.rs` | move/split | `crates/standards/src/commands/sync/confirm.rs` (adapter) + application authorization policy | #12/#24 | confirmation uses Core interaction; threshold policy remains domain/application. |
| `crates/standards/src/commands/sync/execute.rs` | split | `application/synchronization.rs` + `infrastructure/github/labels.rs` + command report mapping | #23/#24/#12 | currently mixes planning, remote calls, confirmation, and reporting. |
| `crates/standards/src/commands/sync/plan.rs` | split | `domain/labels/plan.rs` (pure) + command rendering | #22/#24 | pure plan selection/format data in domain; printing in command/output. |
| `crates/standards/src/commands/sync/report.rs` | move/split | `commands/sync/report.rs` or `application/synchronization.rs` result mapping | #24/#12 | report formatting stays edge; result model in application/domain. |
| `crates/standards/src/commands/sync/target.rs` | move/split | `application/synchronization/target.rs` + `infrastructure/git/origin.rs` | #23/#24 | git origin discovery is infrastructure; target selection policy is application. |

### Standards crate - domain (`standard/*` current)

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/standards/src/standard/mod.rs` | replace/split | `crates/standards/src/domain/mod.rs` (and temporary re-exports during migration) | #22/#25 | old mixed "standard" bucket removed; domain/application/infrastructure replace it. |
| `crates/standards/src/standard/adoption.rs` | move/split | `crates/standards/src/domain/adoption/{mod,model}.rs` | #22 | pure adoption model/defaults/precedence rules; no file IO. |
| `crates/standards/src/standard/catalog.rs` | move | `crates/standards/src/domain/artifacts/catalog.rs` | #22 | artifact catalog/gates/handling are domain data/policy. |
| `crates/standards/src/standard/config.rs` | split | `crates/standards/src/domain/adoption/legacy_record.rs` + `crates/standards/src/infrastructure/documents/legacy_config_toml.rs` + `infrastructure/migration/legacy_record.rs` | #22/#23 | parsing/writing TOML is infrastructure; schema meaning is domain/migration. |
| `crates/standards/src/standard/engine.rs` | split/delete | `crates/standards/src/application/adoption/{init,update}.rs`, `application/locking.rs` support, `application/ports/*`, domain plan services | #22/#23/#24/#25 | current god module mixing prompts, resolution, rendering, labels, filesystem, manifest/lock writes. No final `engine.rs`. |
| `crates/standards/src/standard/labels/mod.rs` | move | `crates/standards/src/domain/labels/mod.rs` | #22 | pure label types/marker/normalization contracts. |
| `crates/standards/src/standard/labels/effective.rs` | move | `crates/standards/src/domain/labels/effective.rs` | #22 | pure selection/collision logic. |
| `crates/standards/src/standard/labels/local.rs` | split | `crates/standards/src/domain/labels/overrides.rs` + `infrastructure/documents/label_overrides_{toml,yaml}.rs` | #22/#23 | data model/validation in domain; parsing/serialization in infrastructure. |
| `crates/standards/src/standard/labels/manifest.rs` | split | `crates/standards/src/domain/labels/manifest.rs` + `infrastructure/documents/labels_yaml.rs` + `infrastructure/workspace/labels_source.rs` | #22/#23 | snapshot/file reads are infrastructure; manifest rules in domain. |
| `crates/standards/src/standard/labels/protect.rs` | move | `crates/standards/src/domain/labels/protect.rs` | #22 | deletion threshold/protection policy is pure domain. |
| `crates/standards/src/standard/labels/remote.rs` | split | `crates/standards/src/application/ports/label_remote.rs` + `crates/standards/src/infrastructure/github/labels.rs` | #23/#24 | `gh`/process execution is infrastructure behind application port. |
| `crates/standards/src/standard/lockfile.rs` | split | `crates/standards/src/domain/manifest/lockfile.rs` + `infrastructure/documents/lockfile_toml.rs` | #22/#23 | model/validation/render deterministic in domain; file IO in infrastructure. |
| `crates/standards/src/standard/manifest.rs` | split | `crates/standards/src/domain/manifest/mod.rs` + `infrastructure/documents/manifest_toml.rs` | #22/#23 | schema/validation/canonicalization domain; TOML read/write infrastructure. |
| `crates/standards/src/standard/materialize.rs` | split | `crates/standards/src/domain/artifacts/plan.rs` + `crates/standards/src/application/adoption/materialize.rs` + `infrastructure/workspace/fs.rs` | #22/#23/#24 | pure plan diff in domain; apply workflow in application; filesystem writes in infrastructure. |
| `crates/standards/src/standard/overrides.rs` | split | `crates/standards/src/domain/adoption/overrides.rs` + `infrastructure/documents/overrides_toml.rs` + `infrastructure/migration/legacy_local_yaml.rs` | #22/#23 | legacy YAML migration is infrastructure/migration; override model is domain. |
| `crates/standards/src/standard/render.rs` | split | `crates/standards/src/domain/artifacts/render.rs` (pure template decisions) + `infrastructure/templates/render.rs` (snapshot reads/bytes) | #22/#23 | no direct snapshot/filesystem access in domain; deterministic render policy separated from IO. |

### Standards crate - versioning/source acquisition (`version/*` current, both version paths)

The current code has two "version" concepts that must be separated:

1. **Application/CLI version** (binary/package version) - currently owned by
   `crates/cli`/`crates/core` (`env!("CARGO_PKG_VERSION")`, root `-V/--version`).
   Target owner: `cli`/`cli-core` (application version surface). No standards
   ownership.
2. **Standard source/version resolution** (release/tag/commit snapshot selection
   and cache) - currently owned by `crates/standards/src/version/*`.
   Target owner: `standards::domain::source` (pure values/policy) +
   `standards::application::sources` (use cases/ports) +
   `standards::infrastructure::{github,cache,documents}` (IO).

"Both versions paths" in this migration therefore means: the app-version path in
Core/CLI and the standards-source version path in `standards/src/version/*`.
The `version` module name is removed from standards; use `source`/snapshot/cache
naming.

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/standards/src/version/mod.rs` | delete/replace | `crates/standards/src/domain/source/mod.rs`, `application/sources.rs`, `infrastructure/*` module roots | #22/#23/#25 | no final `version/mod.rs`; split by responsibility. |
| `crates/standards/src/version/source.rs` | move/split | `crates/standards/src/domain/source/{source,repository}.rs` | #22 | pure `Source`/repo identity parsing/validation. No transport errors. |
| `crates/standards/src/version/resolve.rs` | split | `crates/standards/src/domain/source/selection.rs` + `crates/standards/src/application/sources/resolve.rs` | #22/#23/#24 | semver/constraint matching is pure domain; transport/store orchestration is application. |
| `crates/standards/src/version/provision.rs` | split | `crates/standards/src/application/ports/snapshot_transport.rs` + `application/sources/provision.rs` + `domain/source/resolved.rs` | #22/#23/#24 | transport trait becomes application port; provisioning workflow in application; commit/ref invariants in domain. |
| `crates/standards/src/version/snapshot.rs` | split | `crates/standards/src/application/ports/snapshot.rs` (read port) + `crates/standards/src/infrastructure/workspace/snapshot_fs.rs` | #23/#24 | filesystem snapshot reader is infrastructure adapter implementing a port. |
| `crates/standards/src/version/store.rs` | move/split | `crates/standards/src/application/ports/cache.rs` + `crates/standards/src/infrastructure/cache/store.rs` | #23/#24 | local cache layout/atomic publish is infrastructure; application depends on port. |
| `crates/standards/src/version/archive.rs` | move | `crates/standards/src/infrastructure/cache/archive.rs` (or `infrastructure/documents/archive.rs`) | #23 | tar/gzip extraction and safety checks are infrastructure. |
| `crates/standards/src/version/github.rs` | move/split | `crates/standards/src/infrastructure/github/{client,releases,refs}.rs` | #23 | reqwest/tokio/auth/HTTP mapping only; implements application ports. |

### Standards crate - support / tests

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/standards/src/test_support.rs` | move/split | `crates/standards/src/test_support.rs` (test-only) or `crates/standards/tests/support/mod.rs` | #22/#23 | keep fixtures/fakes near adapters; remove unused helpers; no production exposure. |

### Test files (mapped for completeness)

These are not production files, but they are mapped so the migration keeps
coverage aligned with the ownership contract.

| Current path | Action | Target | Owner task | Notes |
| --- | --- | --- | --- | --- |
| `crates/cli/tests/cli.rs` | update/move | `crates/cli/tests/cli.rs` | #21/#24/#11/#12/#25 | end-to-end CLI black-box tests for all 8 final commands, output modes, exit codes, aliases, no-mutation dry-run. |
| `crates/core/tests/cli.rs` | move/split | `crates/cli-core/tests/cli.rs` and/or `crates/cli/tests/cli.rs` | #21/#25 | generic runtime/registry/output tests stay in cli-core; binary behavior in cli. |
| `crates/core/tests/planned.rs` | move | `crates/cli-core/tests/planned.rs` | #21 | planned pipeline contract tests (prepare/authorize/simulate/apply). |
| `crates/standards/tests/remote.rs` | split | `crates/standards/tests/{remote,infrastructure_github}.rs` or module tests near infra | #23/#24/#13 | adapter contract tests for remote flows; end-to-end command behavior moves/duplicates as CLI tests as needed. |

## Old context/error conversions and Core content

Current code that must be removed or replaced by the target contracts:

| Current item | Current location | Problem | Target | Task |
| --- | --- | --- | --- | --- |
| `CommandError` with `reported()`/stringly categories | `crates/core/src/command.rs` | mixes transport/reporting concern into error type; allows "already reported" flow | `cli-core::error` structured error kind/code/message/exit mapping; adapters return typed errors, renderer owns output | #21 |
| `Error::to_command_error` | `crates/standards/src/lib.rs` | standards owns conversion into Core error shape directly | standards command edge maps `StandardsError` -> `cli-core` error via explicit adapter; application/domain errors remain framework-agnostic | #24/#25 |
| `RunContext { stdout, stderr, format, verbose }` in standards | `crates/standards/src/lib.rs` | duplicate output/runtime context outside Core | use `cli-core` execution/output context; standards use cases return typed reports/results | #24/#25 |
| `standards::run` writing stderr and returning `ExitCode` | `crates/standards/src/lib.rs` | domain/command module owns process exit behavior | CLI/Core edge owns exit; bootstrap/commands return `Result` | #24/#25 |
| `CommandContext.services` + ad-hoc service bag | `crates/core/src/command.rs` | generic but under-specified service passing | explicit capability/adapter injection in Core execution context; standards receives application ports from bootstrap | #21/#24 |
| `register_raw_with_formats` / raw handler closure | `crates/cli/src/lib.rs`, `crates/core/src/command.rs` | leaks standards format validation and execution into registration closure | standards command adapter declares capabilities; Core enforces format/capability; bootstrap only wires | #21/#24 |
| `core::builtin_registry` registering greet | `crates/core/src/lib.rs` | Core owns functional command content | remove; CLI registers `version` command; Core has no built-in functional commands | #21/#25 |
| `commands/greet` module | `crates/core/src/commands/greet.rs` | sample functional command in Core | delete; `version` command in CLI/Core generic command set | #21/#25 |
| direct `writeln!`/`eprintln!` in command/domain paths | standards commands/engine/materialize | bypasses output contract | return structured results/diagnostics; Core output renders | #24/#11/#12/#25 |

## Obsolete manifests and crates

| Current manifest/crate | Final state | Task |
| --- | --- | --- |
| `crates/core/Cargo.toml` + `crates/core/src/*` | removed; replaced by `crates/cli-core` | #21 creates replacement, #25 removes old crate |
| `crates/versioning/*` (if reintroduced) | must not exist | #13/#25 guardrail (none exists now) |
| any temporary shim crate added during migration | removed before close | #25 |

## Verification checklist for migration PRs

- [ ] No production Rust file remains unmapped.
- [ ] Every moved file has boundary-correct imports (no forbidden edges).
- [ ] No temporary bridge lacks owner/removal task.
- [ ] `crates/core` and `greet` are gone by #25.
- [ ] `standards/src/version/*` is gone by #25; source/snapshot/cache/domain naming is in place.
- [ ] `standard/engine.rs` is gone by #25; use cases/adapters own the flow.
- [ ] CLI/Core/Standards tests cover the command matrix and dry-run/confirmation behavior.
- [ ] #13 enforces the graph/layout/import rules defined in the architecture README.
