# Standards command migration contract (#24)

This document defines the handoff API and ownership for the remaining Standards
command migrations.

## Ownership

- #24 (done here): CLI composition/bootstrap, typed `list`/`show`/`versions`
  commands, inspection/sources application use cases, and the application
  interfaces below.
- #11: implement and register `init` and `update` using the adoption interfaces.
- #12: implement and register `lock` and `sync` using the lock/sync interfaces.

No command migration is implemented twice. #11/#12 consume these interfaces; they
do not add competing use cases or duplicate label composition.

## CLI composition (stable after #24)

- `crates/cli/src/bin/{ailura,alu}.rs` are minimal entry points.
- `crates/cli/src/bootstrap.rs` composes the `ailura_core::Registry` and
  registers the root `version` command (`v`) and module features.
- Root `version` reports application name/version (`ailura`, workspace package
  version), not framework internals.
- Standards module is registered through one exported function:
  `standards::register(&mut ailura_core::Registry)`.
- CLI contains no per-command Standards request/arg/match/domain logic.

## Standards group (stable after #24)

`standards::register` builds one `ailura_core::Group` (`standards`, alias `s`)
and registers commands. Group aliases are registered once; shared source/repo
selection lives in `crates/standards/src/commands/inputs/source.rs`.

Typed (new common runtime):

| Command | Alias | Input | Output | Notes |
|---|---|---|---|---|
| `list` | `ls` | `SourceArgs` (`--repo`, `--branch`, `--rev`) | `application::inspection::ListOutput` | human/json |
| `show` | `sh` | `SourceArgs` + `path` | `application::inspection::ShowOutput` | human/json/raw; raw preserves bytes |
| `versions` | `v` | `SourceArgs` + `--remote`/`--download`/`--refresh` | local/remote/download output | human/json; local works offline |

Temporary raw adapters (removal owner #11/#12): `init`, `update`, `lock`, `sync`
remain registered inside the Standards group as labeled temporary adapters until
#11/#12 migrate them to typed planned commands.

## Application ports/use cases (stable after #24)

### Inspection (`crates/standards/src/application/inspection.rs`)

```rust
pub trait SnapshotSource {
    fn snapshot(&self, repo: &str, source: &Source) -> Result<Snapshot, Error>;
}

pub fn list(snapshot: &Snapshot) -> Result<ListOutput, Error>;
pub fn show(snapshot: &Snapshot, path: &str) -> Result<ShowOutput, Error>;
```

- No output formats, streams, CLI context, or Clap.
- Preserves numbering/ordering from snapshot listing, origin/revision metadata,
  missing-path errors, and raw bytes via `Snapshot::read_bytes`.

### Sources (`crates/standards/src/application/sources.rs`)

```rust
pub trait VersionSources {
    fn list_local(&self, repo: &str) -> Result<LocalVersionsOutput, Error>;
    fn list_remote(&self, repo: &str) -> Result<RemoteVersionsOutput, Error>;
    fn download(&self, repo: &str, requested: &str, refresh: bool) -> Result<DownloadOutput, Error>;
}

pub fn list_local(store: &Store, repo: &str) -> Result<LocalVersionsOutput, Error>;
pub fn list_remote(transport: &dyn Transport, repo: &str, store: &Store) -> Result<RemoteVersionsOutput, Error>;
pub fn download(transport: &dyn Transport, store: &RepositoryStore, requested: &str, refresh: bool) -> Result<DownloadOutput, Error>;
```

- No output formats, streams, CLI context, or Clap.
- Preserves numbering, downloaded markers, commit metadata, offline local
  listing, and download/refresh behavior.

## #11/#12 handoff interfaces

Defined in `crates/standards/src/application/adoption.rs`.

### Adoption (init/update, owner #11)

```rust
pub struct AdoptionPrepareInput { pub repo, source, path, options, interactive, non_interactive }
pub struct AdoptionPlan { pub repo, source, path, options, changes, warnings }
pub struct AdoptionReport { pub path, dry_run, changed, conflicts, warnings }

pub trait AdoptionUseCase {
    fn prepare(&self, input: AdoptionPrepareInput) -> Result<AdoptionPlan, Error>;
    fn apply(&self, plan: AdoptionPlan) -> Result<AdoptionReport, Error>;
}
```

- `prepare` is read-only (no mutations). `apply` performs mutations.
- Uses #22 models (`standard::adoption::Adoption`, config/manifest/overrides)
  and #23 ports (`version::store::Store`, transport/source resolution).
- #11 owns implementation and registration of typed `init`/`update` commands.

### Lock (owner #12)

```rust
pub struct LockPrepareInput { pub repo, source, path }
pub struct LockPlan { pub path, source, pending, lockfile }
pub struct LockReport { pub path, dry_run, written, pending }

pub trait LockUseCase {
    fn prepare(&self, input: LockPrepareInput) -> Result<LockPlan, Error>;
    fn apply(&self, plan: LockPlan, dry_run: bool) -> Result<LockReport, Error>;
}
```

- Uses #22 models (`standard::lockfile::Lockfile`, manifest, labels/overrides)
  and #23 ports.
- #12 owns implementation and registration.

### Sync (owner #12)

```rust
pub struct SyncPrepareInput { pub repo, request }
pub struct SyncPlan { pub target, selected, managed, remote, actions, warnings }
pub struct SyncReport { pub target, dry_run, applied, warnings }

pub trait SyncUseCase {
    fn prepare(&self, input: SyncPrepareInput) -> Result<SyncPlan, Error>;
    fn apply(&self, plan: SyncPlan, dry_run: bool) -> Result<SyncReport, Error>;
}
```

- Uses #22 models (`standard::labels`/manifest/overrides) and #23 ports.
- #12 owns implementation and registration.

## Boundary rules

- No `Store::open`, `GitHub::new`, `std::fs`, `git`/`gh`, `InquirePrompter`,
  stdout/stderr, or env access from application or thin command handlers.
- Command-specific human/raw formatting only through Core output contract;
  prompts only through injected Core interaction.
- No generic `shared`/`ext`/`action` buckets.
