# Ailura CLI architecture

This document is the normative architecture and migration contract for the
`ailuracollective/cli` workspace (issue #5, task #20). It defines the implemented boundaries of #21–#25. Moving files without enforcing these
boundaries does not complete the architecture.

## Status and scope

- The workspace has one typed dispatch path. See the migration record for removed internals.
- Workspace members (exactly four): `cli`, `cli-core`, `factory-daemon`, `standards`.
- Internal breaking changes are permitted in alpha. Public CLI behavior and
  persisted data are preserved unless a separate reviewed issue says otherwise.
- The standalone Git hook package is not a workspace member and is not an application dependency.
- No DI container, no speculative abstraction, no mandatory async, no CQRS, no dynamic plugins.
- A new application crate requires a separate reviewed issue that updates this
  contract, the conformance guide, and the architecture checks together.

## Crate and layer graph

```mermaid
flowchart TD
    subgraph CLI["cli (composition root)"]
        BIN["bin/ailura.rs, bin/alu.rs"]
        BOOT["bootstrap.rs / commands wiring"]
        BIN --> BOOT
    end

    subgraph CORE["cli-core (generic framework)"]
        direction TB
        COREMOD["command / registry / input / execution<br/>output / interaction / adapters / error"]
    end

    subgraph STD["standards (domain module)"]
        direction TB
        SCMD["commands/ (thin adapters)"]
        APP["application/ (use cases + ports)"]
        DOM["domain/ (pure model, policies)"]
        INF["infrastructure/ (github/git/fs/cache/docs)"]
        SBOOT["bootstrap.rs"]
        SCMD --> APP
        APP --> DOM
        INF --> DOM
        INF -. "implements ports" .-> APP
        SBOOT --> SCMD
        SBOOT --> APP
        SBOOT --> INF
    end

    subgraph FACTORY["factory-daemon (domain module, opt-in)"]
        direction TB
        FCMD["commands/ (thin adapters)"]
        FAPP["application/ (use cases + ports)"]
        FDOM["domain/ (pure model, policies)"]
        FINF["infrastructure/ (github_events / linux_service)"]
        FBOOT["bootstrap.rs"]
        FCMD --> FAPP
        FAPP --> FDOM
        FINF --> FDOM
        FINF -. "implements ports" .-> FAPP
        FBOOT --> FCMD
        FBOOT --> FAPP
        FBOOT --> FINF
    end

    BOOT -->|"depends on"| CORE
    BOOT -. "optional feature: standards" .-> SBOOT
    BOOT -. "optional feature: factory" .-> FBOOT
    SCMD -->|"uses Core contracts"| CORE
    FCMD -->|"uses Core contracts"| CORE

    BOOT x-. "FORBIDDEN: internals / concrete IO" .-x INF
    BOOT x-. "FORBIDDEN: internals / concrete IO / requests" .-x FINF
    CORE x-. "FORBIDDEN: no workspace / Ailura deps" .-x STD
    CORE x-. "FORBIDDEN: no workspace / Ailura deps" .-x FACTORY
    STD x-. "FORBIDDEN: no factory dependency" .-x FACTORY
    DOM x-. "FORBIDDEN: no outer layers / IO" .-x APP
    DOM x-. "FORBIDDEN: no outer layers / IO" .-x INF
    APP x-. "FORBIDDEN: no commands / core / infra" .-x SCMD
    FDOM x-. "FORBIDDEN: no outer layers / IO / HTTP / CLI" .-x FAPP
    FDOM x-. "FORBIDDEN: no outer layers / IO / HTTP / CLI" .-x FINF
    FAPP x-. "FORBIDDEN: no commands / core / infra" .-x FCMD
```

Dependency directions (allowed):

| From | May depend on | Must not depend on |
| --- | --- | --- |
| `cli` | `cli-core`, `standards` (optional feature only), `factory-daemon` (optional feature only), `clap`/wiring crates needed for composition | `standards` or `factory-daemon` domain/application/infrastructure internals, GitHub/Git/filesystem/cache clients, request handlers, per-command business inputs |
| `cli-core` | std, `clap`, `serde`/`serde_json`, prompt/terminal/clipboard abstractions, generic error/runtime crates | any workspace crate, Ailura/standards/factory names, repository sources, artifact paths, GitHub/Git/filesystem business logic |
| `standards::commands` | `cli-core` contracts, `standards::application` use-case requests/results/ports, `clap` arg mapping | `standards::infrastructure` concrete types, `reqwest`/`tokio`/`toml_edit`/`tar`/`flate2`, filesystem/network details |
| `standards::application` | `standards::domain`, application-owned port traits/types | `standards::commands`, `standards::infrastructure`, `cli-core`, `clap`, terminal/prompt/clipboard implementations |
| `standards::domain` | std/core and pure data crates only when justified (none expected) | every other workspace layer, IO, network, filesystem, process, time, environment, serialization formats, CLI/framework types |
| `standards::infrastructure` | `standards::domain` types, `standards::application` ports, concrete IO crates (`reqwest`, `tokio`, `toml_edit`, `flate2`, `tar`, `serde_*`, `std::fs/process`) | `standards::commands`, `cli-core`, `cli` |
| `standards::bootstrap` | `standards::application`, `standards::infrastructure`, `standards::commands` wiring needs | `cli` |
| `factory-daemon::commands` | `cli-core` contracts, `factory-daemon::application` use-case requests/results/ports, `clap` arg mapping | `factory-daemon::infrastructure` concrete types, HTTP/server/process/service concrete details |
| `factory-daemon::application` | `factory-daemon::domain`, application-owned port traits/types | `factory-daemon::commands`, `factory-daemon::infrastructure`, `cli-core`, `clap`, HTTP/server/process/service implementations |
| `factory-daemon::domain` | std/core and pure data crates only when justified (none expected) | every other workspace layer, IO, network, filesystem, process, time, environment, serialization formats, CLI/framework types, HTTP |
| `factory-daemon::infrastructure` | `factory-daemon::domain` types, `factory-daemon::application` ports, concrete IO crates | `factory-daemon::commands`, `cli-core`, `cli` |
| `factory-daemon::bootstrap` | `factory-daemon::application`, `factory-daemon::infrastructure`, `factory-daemon::commands` wiring needs | `cli` |

`cli-core` has no workspace dependency. `standards` and `factory-daemon` depend
on `cli-core` for command contracts only; their application/domain layers do not
import `cli-core`. A `domain` module must never import outer layers. An
`application` module must not import commands, `cli-core`, or concrete
infrastructure. Neither `standards` nor `cli-core` depends on `factory-daemon`.

## Required target layout

```text
crates/
  cli/
    Cargo.toml
    src/
      bin/
        ailura.rs
        alu.rs
      commands/            # CLI composition registrations, no business logic
      bootstrap.rs         # wires Core registry + optional module bootstraps
      lib.rs
    tests/
  cli-core/
    Cargo.toml
    src/
      command/             # Command/PlannedCommand metadata and contracts
      registry/            # static registration, groups, collision checks
      input/               # argument schema, provenance, resolution, validation
      execution/           # parse/resolve/validate/prepare/authorize/execute/render
      output/              # human/json/raw rendering, envelopes, writers
      interaction/         # prompt/confirmation mode contracts (no concrete UI)
      adapters/            # terminal/prompt/clipboard concrete adapters
      error.rs             # structured error + exit mapping
      lib.rs
    tests/
  factory-daemon/
    Cargo.toml
    src/
      commands.rs          # thin Clap/Core adapters; no business rules
      application.rs       # use cases + outbound ports
      domain.rs            # pure model, policies
      infrastructure/      # concrete adapters
        github_events.rs   # GitHub delivery intake boundary
        linux_service.rs   # Linux service management boundary
        mod.rs
      bootstrap.rs         # composes adapters for the CLI (no listener/command yet)
      lib.rs
    tests/
  standards/
    Cargo.toml
    src/
      commands/            # thin Clap/Core adapters; no business rules
      application/         # use cases + outbound ports
        adoption.rs
        locking.rs
        synchronization.rs
        inspection.rs
        sources.rs
        ports.rs
      domain/              # deterministic types, invariants, plans, policies
        adoption.rs
        manifest/
        artifacts/
        labels/
        source/
      infrastructure/      # concrete IO/serialization/process adapters
        github/
        git/
        workspace/
        cache/
        documents/
        templates/
        migration/
      bootstrap.rs         # composes concrete adapters for the CLI
      error.rs             # standards error taxonomy mapped at command edge
      lib.rs
    tests/
```

Leaf splits under these directories may vary when a documented justification
exists in the migration record, but the top-level ownership and dependency
directions above are mandatory.

## Ownership table

| Area | Owner | Owns | Does not own |
| --- | --- | --- | --- |
| Binary names, package version, process entry | `cli` | `ailura`/`alu` binaries, `CARGO_PKG_VERSION` surface, feature selection, registry/bootstrap composition | command parsing rules, domain decisions, network/filesystem implementations |
| Generic command contract | `cli-core::command` | `Command`, `PlannedCommand`, metadata, capability declarations, typed input/output traits | standards command names/semantics, artifact knowledge |
| Registration/dispatch | `cli-core::registry` | static registration, groups, alias/collision validation, lookup | command business logic, dynamic plugins |
| Input resolution | `cli-core::input` | field schema, provenance, flag/env/config/default precedence, validation, alias rules | prompt UI rendering, domain-specific field meaning |
| Execution pipeline | `cli-core::execution` | parse -> resolve -> validate -> prepare -> authorize -> execute/simulate -> render -> exit; dry-run/confirmation orchestration | domain plan construction internals, concrete adapters |
| Output contract | `cli-core::output` | human/json/raw writers, JSON envelope, stderr diagnostics, exit-code mapping | command-specific report wording beyond typed render output |
| Interaction contracts | `cli-core::interaction` | prompt/confirmation/terminal capability traits, non-interactive policy | `inquire` widget choices, standards questions |
| Core adapters | `cli-core::adapters` | `inquire` prompter, TTY detection, stdout/stderr/clipboard adapters | domain prompts, GitHub/git/filesystem access |
| Standards command adapters | `standards::commands` | Clap arg shapes, command metadata, mapping to application requests, calling Core execution/render | GitHub/git/filesystem IO, business rules, plan algorithms |
| Standards use cases | `standards::application` | adoption/update/lock/sync/inspect/source use cases, transaction boundaries, port traits | CLI parsing, prompt widgets, concrete HTTP/git/toml/tar implementations |
| Standards domain | `standards::domain` | manifest/lockfile/adoption/artifact/label/source models, invariants, desired state, reconciliation plans, policies | reading/writing files, network, process execution, terminal, serialization formats |
| Standards infrastructure | `standards::infrastructure` | GitHub transport, git origin discovery, workspace/filesystem, cache/store, document codecs, template rendering, legacy migration | command routing, prompt decisions, domain policy choices |
| Standards bootstrap | `standards::bootstrap` | concrete adapter selection and command registration wiring for CLI feature | business rules, CLI framework internals |
| Factory command adapters | `factory-daemon::commands` | Clap arg shapes, command metadata, mapping to application requests, calling Core execution/render | GitHub intake, Linux service management, business rules, concrete infrastructure |
| Factory use cases | `factory-daemon::application` | use cases, transaction boundaries, port traits | CLI parsing, HTTP handlers, concrete service/process implementations |
| Factory domain | `factory-daemon::domain` | deterministic types, invariants, plans, policies | IO, network, process, CLI/framework types, HTTP |
| Factory infrastructure | `factory-daemon::infrastructure` | concrete adapters; `github_events` for GitHub delivery intake, `linux_service` for Linux service management | command routing, domain policy choices, request handling in CLI composition root |
| Factory bootstrap | `factory-daemon::bootstrap` | concrete adapter selection and command registration wiring for CLI feature | business rules, CLI framework internals, request handling |

## Composition entry points

`cli::bootstrap::registry` registers the typed `version` command and calls
`standards::register` / `factory_daemon::register` when their features are
enabled. `standards::bootstrap` constructs infrastructure adapters and injects
them at registration. `factory-daemon::bootstrap` is the composition boundary
for the Factory module; it registers modules only and does not handle requests.
Domain/application use cases depend on their own ports; parsing the CLI and
producing terminal diagnostics stay at the command edge.

## Ownership examples (normative)

The examples below fix ownership for cases that are easy to misplace.

### Prompt

- `cli-core::interaction` owns prompt/confirmation *contracts*: `Prompter`,
  interaction mode, non-interactive/TTY policy, confirmation gates.
- `cli-core::adapters` owns the concrete `inquire` implementation.
- `standards::commands` owns which prompt is asked for a standards command and
  maps the answer into an application request.
- `standards::application` owns whether a decision is required/missing.
- `standards::domain` owns validity of the answered value (for example owner
  format, label schema constraints).

```rust
// cli-core::interaction (contract)
pub trait Prompter {
    fn confirm(&self, prompt: &str, default: bool) -> Result<bool, PromptError>;
    fn select(&self, prompt: &str, options: &[&str], default: usize) -> Result<usize, PromptError>;
    fn text(&self, prompt: &str, default: Option<&str>) -> Result<String, PromptError>;
}

// standards::commands (adapter) maps prompt answers -> application request.
let mode = interaction::resolve_mode(request.interactive, request.non_interactive, services.is_tty)?;
let request = SyncRequest::from_flags(flags, mode)?; // no remote call here

// standards::domain (policy/value)
pub struct Owner(String);
impl Owner::parse(raw: &str) -> Result<Self, DomainError> { /* @user, @org/team, email */ }
```

### Label policy

- `standards::domain::labels` owns label identity, marker rules, case-mismatch
  detection, managed/unmanaged classification, collision rules, deletion
  threshold policy, and sync/delete plan calculation.
- `standards::application::synchronization` owns the use case: load manifest +
  overrides + remote labels, ask domain for a plan, enforce confirmation/force,
  call remote port, return report.
- `standards::infrastructure::github` owns GitHub label list/create/update/delete
  HTTP calls and response mapping.
- `standards::commands` owns CLI flags (`--delete-unmanaged`, `--force`,
  `--dry-run`, `--yes`) and output formatting.

```rust
// domain: pure policy, no IO
pub fn deletion_plan(managed: &LabelSet, remote: &RemoteLabelNames, keep: &KeepSet) -> DeletePlan { /* ... */ }

// application: orchestration through ports
let remote = self.remote.list(&repo)?;             // port
let plan = labels::plan_sync(&desired, &remote)?;  // domain
self.authorizer.confirm_delete(&plan, &request)?;   // application policy/port
self.remote.apply(plan)?;                           // port
```

### GitHub request

- `standards::application::ports` owns the outbound port trait (for example
  `ReleaseCatalog`, `SnapshotTransport`, `LabelRemote`).
- `standards::infrastructure::github` owns `reqwest`/auth/header/URL/rate-limit
  mapping and GitHub DTO deserialization.
- `standards::domain` owns repository identity/value validation and version
  selection rules that are pure (for example semver constraint matching).
- `cli-core` owns no GitHub concept.

```rust
// application port
pub trait ReleaseCatalog {
    fn latest_release(&self, repo: &RepositoryId) -> Result<TagName, PortError>;
    fn releases(&self, repo: &RepositoryId) -> Result<Vec<TagName>, PortError>;
}

// infrastructure adapter
pub struct GitHubClient { http: reqwest::Client, token: Option<Token>, runtime: tokio::runtime::Runtime }
impl ReleaseCatalog for GitHubClient { /* GitHub API calls */ }
```

### Manifest codec

- `standards::domain::manifest` owns the manifest model, invariants, and
  canonicalization rules (schema version, required fields, module normalization,
  source/channel compatibility).
- `standards::infrastructure::documents` (or `manifest` codec under
  infrastructure) owns TOML/YAML parsing and serialization (`toml_edit`,
  `serde_yaml_ng`) and file read/write.
- `standards::application` owns load/validate/save workflows and migration
  decisions.
- `standards::commands` owns presenting validation errors.

```rust
// domain: deterministic validation/canonical form
pub struct Manifest { schema_version: SchemaVersion, modules: Modules, source: SourceSpec, /* ... */ }
impl Manifest::validate(&self) -> Result<(), ManifestError> { /* pure */ }

// infrastructure: codec
pub fn read_manifest(path: &Path) -> Result<ManifestDocument, DocumentError> { /* toml_edit */ }
pub fn write_manifest(path: &Path, manifest: &Manifest) -> Result<(), DocumentError> { /* deterministic */ }
```

### Snapshot

- `standards::domain::source` owns source identity/value objects (`Source`,
  `RepositoryId`, `Reference`, commit identity rules as pure values).
- `standards::application::sources` owns the resolve/provision use case:
  select reference, resolve commit, reuse/fetch/publish, return snapshot handle.
- `standards::infrastructure::github` owns remote reference resolution and
  archive download.
- `standards::infrastructure::cache` owns immutable object storage, ref aliases,
  atomic publish.
- `standards::infrastructure::documents`/archive extraction owns tarball
  extraction safety.
- A snapshot *reader* used by application/domain planning is an application port;
  filesystem-backed reading is infrastructure.

```rust
// domain
pub enum Source { LatestRelease, Branch, Rev(Reference) }

// application port
pub trait SnapshotStore {
    fn resolve(&self, repo: &RepositoryId, source: &Source) -> Result<ResolvedSnapshot, PortError>;
}

// infrastructure
pub struct CachedGitHubSnapshots { github: GitHubClient, cache: CacheStore }
impl SnapshotStore for CachedGitHubSnapshots { /* resolve + reuse/fetch */ }
```

### Application version

- `cli` owns the application/package version (`env!("CARGO_PKG_VERSION")`) and
  passes it to `cli-core` registry/metadata.
- `cli` owns the typed root `version` command and its output. Core only supplies generic command rendering.
- `standards` owns standard/source versions (`manifest.source.version`,
  lockfile revision/version, remote release tags). It must not read the CLI
  package version for domain decisions.

```rust
// cli bootstrap
let registry = Registry::new("ailura", env!("CARGO_PKG_VERSION"), "Ailura command line interface.");

// standards domain/application
pub struct StandardVersion(String); // version of the standard, not the CLI binary
```

## Command paths and capability matrix

The eight final command paths (issue #5) are:

| Canonical path | Alias | Command kind | Human | JSON | Raw | Dry-run | Interactive/confirm/force | Verbose |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| `version` | `v` | read | yes | yes | no | no | no | no |
| `standards list` | `standards ls`, group `s` | read | yes | yes | no | no | no | no |
| `standards show` | `standards sh` | read | yes | yes | yes (default-compatible) | no | no | no |
| `standards versions` | `standards v` | read/download | yes | yes | no | no | no | no |
| `standards init` | `standards i` | planned mutation | yes | yes | no | yes | yes | no |
| `standards update` | `standards u` | planned mutation | yes | yes | no | yes | yes | no |
| `standards lock` | `standards l` | planned mutation | yes | yes | no | yes | no (no prompt/force; mutation is local record write) | no |
| `standards sync` | `standards sy` | planned mutation/remote sync | yes | yes | no | yes | yes | yes |

Global/Core flags and reservations:

| Flag | Meaning | Notes |
| --- | --- | --- |
| `-h`, `--help` | help | reserved by Core/Clap |
| `-V`, `--version` (root) | application version | root only; alias command also exists |
| `-o`, `--output <human\|json\|raw>` | output format | command validates supported format |
| `-i`, `--interactive` | force interactive mode | requires terminal; prompts outside stdout |
| `--ni`, `--non-interactive` | disable prompts | explicit flags/args required |
| `-d`, `--dry-run` | simulate | no domain mutation, no mutation authorization |
| `-y`, `--yes` | confirm mutation | never bypasses protections |
| `-f`, `--force` | explicit overwrite/threshold bypass where defined | never bypasses unrelated protections |
| `-v`, `--verbose` | diagnostics | reserved; only commands that declare support emit verbose diagnostics |

Rules:

- Canonical names and descriptions are mandatory. Aliases are optional and must
  not collide (including inherited/reserved aliases); help/errors use canonical
  names.
- Preserve Clap syntax `-x` and `--xy`; `-xy` remains POSIX grouped short flags.
- Do not invent aliases for every argument. Reserved short flags must not be
  reused by command aliases.
- JSON output is one valid JSON document on stdout. Diagnostics go to stderr.
  Raw output is byte/text passthrough for commands that declare support (`show`).
- No implicit prompts in JSON mode or without a TTY. `--interactive` requires a
  terminal and prompts outside stdout.
- Dry-run performs no domain mutation and requires no mutation authorization.
  Confirmation precedes real mutations. `--force` never bypasses protections.
- `sync` keeps protections and deletion threshold unless force is explicit.

### Final command examples (issue #5)

```text
alu v -o json
{"name":"ailura","version":"<compiled version>"}

alu s i --ni -d --deploy --no-release -o json
# structured simulation report on stdout; no filesystem/network mutation

alu s sy --delete-unmanaged -y -v
# verbose diagnostics on stderr; protections/threshold remain unless --force is explicit
```

## Execution model

Core owns one runtime pipeline for every command:

```text
parse -> resolve -> validate -> prepare (planned only) -> authorize (planned only)
      -> execute or simulate -> render -> exit
```

- `Command` (simple/read): parse/resolve/validate/execute/render.
- `PlannedCommand` (mutation): the same runtime prepares a typed plan, authorizes
  it, then applies or simulates it. There must never be two independent execution
  paths for the same mutation.
- Dry-run runs through prepare/simulation only. It does not mutate domain state
  and does not request mutation authorization.
- Confirmation is an authorization concern. It happens before mutation, never
  after partial mutation.
- Domain/application code returns typed results/errors. Only the Core/CLI edge
  writes process output and maps exit codes.

## Naming, module, and visibility rules

- Use `foo.rs` for a simple leaf module. Use `foo/mod.rs` only when `foo/` has
  real child modules.
- Never keep both `foo.rs` and `foo/mod.rs`.
- No orphan `mod.rs` files, no empty placeholder modules.
- No generic buckets named `shared`, `ext`, `action`, `utils`, `helpers`,
  `common`, or equivalents. Place code by responsibility.
- Prefer `mod`/`pub(crate)`/private items. Public exports are explicit and
  limited to composition APIs and stable contracts.
- Re-export only from deliberate crate/module boundaries (`lib.rs`, owning
  module); do not create pass-through facades that hide ownership.
- Command adapters are thin: argument mapping + use-case call + output mapping.
  No business rule, no direct HTTP/git/filesystem logic.
- Application ports are traits/types owned by application; infrastructure
  implements them.
- Domain types are deterministic and side-effect free.
- Temporary staged bridges may exist only during #21-#25 migration, must be
  listed in `migration.md` with owner and removal task, and must not remain in
  the final tree.

## Testing contract

### Pure unit tests

- Location: next to domain/application modules (`#[cfg(test)]` or `tests/` inside
  the owning crate) without filesystem/network/process dependencies.
- Cover domain invariants and deterministic policies: manifest/lock validation,
  source/version selection, label marker/collision/case-mismatch/deletion plan,
  adoption/config reconciliation, render planning decisions, error mapping where
  pure.
- No `reqwest`, no real git, no temp files unless the test is explicitly an
  adapter test; prefer pure data inputs.

### Adapter contract tests

- Location: infrastructure module tests in `standards` (and Core adapter tests in
  `cli-core` where applicable).
- Cover one concrete adapter against a fake boundary: GitHub transport over
  local HTTP/test doubles, git command adapter over fixture repos, workspace/
  cache/document codecs over temp dirs, prompt/clipboard/terminal adapters over
  injected fakes.
- Assert the port contract (inputs, outputs, error translation), not CLI text.
- Filesystem tests use isolated temp dirs and never depend on developer machine
  state.

### End-to-end CLI tests

- Location: `crates/cli/tests` (black-box process/argv tests) plus focused
  crate integration tests when needed.
- Cover command registration, help/alias behavior, flag parsing, exit codes,
  stdout/stderr separation, JSON/raw/human output, dry-run no-mutation,
  confirmation/force gates, and preserved public behavior for all eight command
  paths.
- Network/git remotes are faked or local; no real GitHub dependency in CI.
- CI must run the contract/regression/integration suite required by #13.

## Dependency validation

Cargo dependency metadata is necessary but not sufficient: it cannot enforce
intra-crate module boundaries.

Required validation (enforced by #13; see the [conformance guide](../../crates/cli/docs/conformance.md)):

1. **Cargo graph checks** (machine-checkable):
   - `cli-core` has no workspace dependencies.
   - `standards` depends on `cli-core` but not on `cli`.
   - `cli` may depend on `standards` only through the declared feature.
   - Forbidden crate edges fail CI.
2. **Syntax-aware module dependency checks** (machine-checkable):
   - Parse Rust source with `syn` (or equivalent syntax-aware tooling) and walk
     `use`/`mod`/qualified paths.
   - Enforce allowed/forbidden edges per module tree: domain cannot import
     application/commands/infrastructure/cli_core; application cannot import
     commands/infrastructure/cli_core; commands cannot import infrastructure.
   - Forbid `reqwest`, `tokio`, `toml_edit`, `flate2`, `tar`, `std::fs`,
     `std::process`, `std::env` in domain/application modules except explicitly
     approved infrastructure adapters.
   - Report file path + offending import path.
3. **Layout checks**:
   - no `utils/helpers/common/shared/action/ext` module names;
   - no orphan `mod.rs` without sibling responsibility;
   - no `foo.rs` + `foo/mod.rs` pair.

Checks run in CI and locally through a documented command. A green Cargo build
alone does not prove architectural conformance.

## Public behavior and data preservation

- Both binaries (`ailura`, `alu`) remain equivalent entry points.
- Existing command names/flags/aliases and historical `--clipboard` /
  `--no-handoff` behavior remain unless a separate reviewed issue changes them.
- `greet` is removed as specified by #5; `version` replaces it.
- `.alu.standards.toml` / `ailura.standards.toml` legacy record behavior remains
  supported through migration infrastructure.
- New manifest/lock/overrides paths (`.ailura/standards/*`) are owned by
  standards domain/infrastructure per migration; no destructive data loss.
- JSON output is structured and stable; raw `show` remains compatible.
- Safety policies remain: no implicit prompts in JSON/non-TTY, no mutation on
  dry-run, confirmation before mutation, deletion threshold/force rules.

## References

- #5, #11, #12, #13, #20
- `docs/architecture/migration.md`
- `.github/CONTRACT.yml`
- `.agents/organization-conventions.md`
