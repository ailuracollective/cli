# T1: Finish #24 - isolate Standards use cases and standardize command adapters

## Specs

S1. CLI composition contains no knowledge of individual Standards command input/output structs.
S2. All four currently typed commands (version/list/show/versions) execute via new common runtime; no legacy versions handler remains.
S3. Integration tests cover both binaries, features on/off, aliases, list/show JSON, show raw byte preservation, local offline versions, remote listing and download/refresh using fakes.
S4. Application tests invoke inspection/sources without terminal or CLI framework; registry tests invoke actual commands rather than legacy enum parsing.
S5. #11 and #12 have documented application contracts and explicit migration ownership; no implementation duplicated.
S6. No new raw registrations, no generic shared/ext/action buckets, no dead code added; all tests pass.

## Tasks

- T1 (S1,S6): Move CLI bootstrap to `cli/src/bootstrap.rs` and `version` to `cli/src/commands/version.rs`; keep bins minimal and registry composition free of Standards input/output struct knowledge. Commit: pending.
- T2 (S2,S6): Extract application inspection/sources use cases with injected ports (no Store::open/GitHub::new/fs/env/stdout in application or thin handlers). Move list/show/versions orchestration to application; make list/show/versions commands thin typed adapters. Remove legacy versions handler/duplication and `commands/shared` usage from migrated commands; keep #11/#12 legacy adapters labeled. Commit: pending.
- T3 (S3,S4,S5,S6): Migrate/add tests (registry invokes actual commands, application tests no terminal/CLI, integration covers both binaries/features/aliases/list/show JSON/raw/local offline/remote/download-refresh with fakes). Confirm handoff doc for #11/#12. Run full tests. Commit: pending.

## Log

L1. User request (verbatim): "termina de implementar esta issue https://github.com/ailuracollective/cli/issues/24"
L2. Delivery decision (no human available for ask-on-risk): `feature-branch-chain` (recorded, not executed).
L3. T1-T3 implemented. CLI bootstrap moved to cli/src/bootstrap.rs; version moved to cli/src/commands/version.rs. Added application/inspection.rs and port-based application/sources.rs (CacheStore/RepositoryCache/SourcesGateway/SnapshotReader); list/show/versions are thin typed adapters with injected gateway; no Store::open/GitHub::new in migrated handlers. Legacy init/update/lock/sync raw adapters remain labeled (#11/#12). Added registry tests with fake gateway (list/show JSON, raw bytes, local offline versions, remote listing, download/refresh) and port-based application tests. `cargo test --workspace` passed (158 passed).
