# Isolate Standards use cases and standardize command adapters

Track issue #24 (part of #5). Blocked by: #21, #22, #23 (all closed). CLI currently builds four raw Standards inputs and dispatches a legacy enum. Standards cli.rs has 652 lines; versions/mod.rs contains both typed and legacy implementations. list/show/versions construct or locate concrete services. init/update/lock/sync migration is already owned by #11/#12.
Source: https://github.com/ailuracollective/cli/issues/24

## Specs

S1. **CLI composition root (verbatim).** "CLI src/bin/{ailura,alu}.rs stays minimal; cli/src/bootstrap.rs composes registry and module features. Move version from Core to cli/src/commands/version.rs, using application package name/version, not framework version. CLI registers Standards group through one exported standards registration function; no per-command request, clap::Arg, match over Standards variants, or domain logic in CLI."

S2. **Standards command structure (verbatim).** "Standards commands/{init,update,lock,sync,list,show,versions}.rs (or folder only if genuinely complex); each owns canonical metadata, aliases, input schema, typed mapping and presentation. Shared adoption/source input only under commands/inputs; no commands/shared, ext, action or cross-command private imports in final state. Register group aliases once and scoped arguments once."

S3. **Inspection/sources application (verbatim).** "application/inspection.rs implements list/show against injected source and snapshot ports; application/sources.rs implements local listing, remote listing, download selection and acquisition. Return typed data without output formats, streams, CLI context or Clap. Move build_list/build_show, local_output/remote_output/download_output business orchestration accordingly. Preserve numbering, raw bytes, sorting, origin/revision metadata, missing path and offline listing behavior."

S4. **Legacy versions removal (verbatim).** "Remove legacy versions::{local,remote,download} functions after migrating their tests to actual typed use cases/registry; do not keep two copies of behavior."

S5. **#11/#12 handoff interfaces (verbatim).** "Define application interfaces for adoption prepare/apply, lock prepare/apply and sync prepare/apply and their typed plans/reports using #22 models and #23 ports. #11 owns implementation and registration of init/update; #12 owns lock/sync. Do not implement competing use cases or duplicate label composition. Document the exact handoff API and inputs in docs/architecture/migration.md."

S6. **DI and boundaries (verbatim).** "Explicit dependency injection at Standards bootstrap; do not call Store::open, GitHub::new, std::fs, git/gh, InquirePrompter, stdout/stderr or env from application or thin command handlers. Command-specific human/raw formatting is allowed only through Core output contract; prompts only through injected Core interaction."

S7. **Compatibility (verbatim).** "Preserve seven Standards commands and root version, agreed aliases and both binaries. --repo source selection and sync target remain distinct IDs. No unsupported branch/rev flags accepted by sync; expose flags only where supported per #5/#12."

S8. **Staging (verbatim).** "Staging: existing raw adapters for #11/#12 may temporarily remain under Standards, not be copied to CLI; label them with removal owner. Do not delete existing features before replacement."

S9. **Acceptance (verbatim).** "CLI composition contains no knowledge of individual Standards command input/output structs. All four currently typed commands (version/list/show/versions) execute via new common runtime; no legacy versions handler remains. Integration tests cover both binaries, features on/off, aliases, list/show JSON, show raw byte preservation, local offline versions, remote listing and download/refresh using fakes. Application tests invoke inspection/sources without terminal or CLI framework; registry tests invoke actual commands rather than legacy enum parsing. #11 and #12 have documented application contracts and explicit migration ownership; no implementation duplicated. No new raw registrations, no generic shared/ext/action buckets, no dead code added; all tests pass."

S10. **Non-goals/constraints (verbatim).** "Completing init/update or lock/sync migration, changing agreed public command behavior, adding Factory. #5 and #20–#23 govern. Alpha allows internal API changes, not silent user-data loss or reduced protections. English; no speculative abstraction or DI container."

## Tasks

| ID | Specs | Route | Commit | Task |
|---|---|---|---|---|
| T1 | S1,S7,S9,S10 | inline | 7c38da1 | Move root version command from Core built-in greet to `crates/cli/src/commands/version.rs` (package name/version); add `cli/src/bootstrap.rs` composition root; make bins minimal; remove greet from Core built-in registry (keep module only if needed by tests, else remove). |
| T2 | S2,S3,S4,S6,S7,S9,S10 | inline | 9da58b1 | Add `standards/src/application/{inspection,sources}.rs` with typed use cases/ports (no IO/CLI deps); move list/show/versions orchestration there; preserve behavior (numbering, raw bytes, sorting, origin/revision metadata, missing path, offline listing). |
| T3 | S2,S6,S7,S8,S9,S10 | inline | 9da58b1 | Migrate list/show/versions to typed Core commands under `standards/src/commands/` with canonical metadata/aliases/input schema/typed mapping/presentation; add `commands/inputs/` for shared source/repo selection; register Standards group via one exported registration function. |
| T4 | S1,S2,S5,S8,S9,S10 | inline | 9da58b1 | Wire CLI to exported standards registration (no per-command knowledge/raw handler); keep #11/#12 commands as explicitly labeled temporary raw adapters inside Standards (removal owner #11/#12); remove legacy enum/dispatch/RunContext legacy paths made obsolete by T1-T3. |
| T5 | S5,S9,S10 | inline | 9da58b1 | Define adoption/lock/sync application interfaces (prepare/apply plans/reports) and document exact #11/#12 handoff API in `docs/architecture/migration.md`. |
| T6 | S4,S9,S10 | inline | 9da58b1 | Migrate/update tests (application tests without terminal/CLI framework; registry tests invoke actual commands; integration tests for both binaries/features/aliases/json/raw/remote/download fakes); remove dead code/legacy versions functions; run full test suite. |

## Log

- L1: User request (verbatim): "Implementa https://github.com/ailuracollective/cli/issues/24"
- L2: Issue #24 scope/acceptance used as spec (S1-S10). Blocking deps #21/#22/#23 closed; #11/#12 remain open and own init/update/lock/sync migration.
- L3: T1 committed as 7c38da1. T2-T6 committed as 9da58b1 (single coherent migration slice; over 400-line slice boundary recorded by commit output).
- L4: Verification: `cargo test --workspace` pass; `cargo test -p cli --no-default-features` pass; `cargo fmt --all -- --check` clean after fmt; `cargo clippy -p cli -p core -p standards --quiet` clean.
