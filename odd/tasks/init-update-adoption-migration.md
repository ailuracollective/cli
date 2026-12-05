# Init/Update adoption migration

Issue: https://github.com/ailuracollective/cli/issues/11 (improvement: migrate init and update to a shared adoption input and domain engine)

## Specs

S1. "Init/i and update/u share AdoptionInput without duplication; --path/-p defaults to ., --codeowners/-c, --keep-codeowners, --no-codeowners mutually exclusive; --policy/--no-policy, --status-comment/--no-status-comment, --comment-author LOGIN, --comment-token SECRET_NAME (name, not value), --release/--no-release, --deploy/--no-deploy, --conventions/--no-conventions; --handoff console|clipboard|none with historical --clipboard/--no-handoff flags; equivalent prompts including author/token, version (do not ask when branch/rev is explicit), owners and handoff." (issue #11)

S2. "Core provides interaction, dry-run, yes, force and JSON. Explicitly resolve overwrite versus force/yes semantics while preserving compatibility and safety." (issue #11)

S3. "Engine does not import Clap/Inquire/commands or write streams; returns typed plan and report; preserve manifest/overrides, legacy migration, validation and conflicts. Review unused Mode and decision persistence; document and separate unapproved functional changes rather than silently fixing them." (issue #11)

S4. "Implement init/update exclusively in the #20–#24 target architecture: commands/init.rs and update.rs own metadata/input mapping/presentation; commands/inputs/adoption.rs owns the shared CLI input; application/adoption owns prepare/apply; domain owns canonical state and plans; infrastructure implements ports. No separate engine with CLI callbacks, no duplicate CommonRequest or cross-command private imports." (issue #11)

S5. "Load existing state through injected ports, resolve all decisions before preparing a complete immutable plan (artifacts, manifest, overrides and legacy migrations), then authorize through CLI Core. Do not mutate during simulation or before authorization; follow the explicit cache policy approved under #23. Select handoff before application and emit after; if delivery fails after application, report actual applied state in exactly one structured response. A failed apply must never be reported as fully successful." (issue #11)

S6. "Use the canonical Manifest and shared label composition from #22. Preserve all meaningful prior decisions and unknown document keys/comments per #23. Never make legacy Config a second active source of truth." (issue #11)

S7. "Register both via the typed/planned runtime. Remove their transitional raw adapters. Do not implement lock/sync or repeat framework changes owned by #21." (issue #11)

S8. "Add fake-port tests proving plan equality for equivalent flags/prompts, no mutation on dry-run/cancellation, handoff before apply, hard protections and one JSON document for success/failure/partial application." (issue #11)

S9. "Acceptance criteria: `alu s i --ni -d --deploy --no-release -o json` produces a report with applied:false and counts, without mutations; equivalent answers produce the same plan; explicit false overrides config true; handoff cancellation occurs before apply; tests cover init/update, branch/rev, conflicts, manifest and historical aliases; no duplicated CommonRequest or direct prompts." (issue #11)

S10. "Preserve existing flags and historical --clipboard and --no-handoff aliases" / "preserve compatibility and safety" (issue #11, #5)

## Tasks

T1. [S4,S7] Restructure command modules: add `commands/init.rs`, `commands/update.rs`, `commands/inputs/adoption.rs` (shared CLI input/args/schema), remove `commands/shared/adoption.rs` and old `commands/init/`+`commands/update/` mod dirs; update `commands/mod.rs`. Route: inline.
T2. [S1,S2,S10] Implement shared adoption CLI input in `commands/inputs/adoption.rs` with all flags/aliases/mutual exclusions/defaults (path -p default ., codeowners -c/--keep-codeowners/--no-codeowners, policy/status-comment/release/deploy/conventions +/-no, comment-author/comment-token, --handoff console|clipboard|none + historical --clipboard/--no-handoff), interaction/dry-run/yes/force/json via core capabilities. Route: inline.
T3. [S3,S4,S5,S6] Create `application/adoption` (prepare/apply) with injected ports, immutable plan, no CLI/prompt/stream deps; load state via ports; resolve decisions then plan (artifacts/manifest/overrides/legacy migration); explicit cache policy (dry-run read-only); handoff selection before apply/emission after; partial-apply reports actual state in one structured response. Route: inline.
T4. [S1,S2,S3,S6,S10] Wire init/update as typed `PlannedCommand`s (metadata/input mapping/presentation only), register via typed/planned runtime, remove raw adapters for init/update in `register.rs`; preserve historical aliases and output/overwrite/force semantics. Route: inline.
T5. [S3,S6] Preserve manifest/overrides/legacy migration, unknown keys/comments, no legacy Config as second source of truth; review unused Mode/decision persistence (document, no silent behavior change). Route: inline (part of T3/T4).
T6. [S8,S9] Add fake-port tests: plan equality flags vs prompts, no mutation on dry-run/cancellation, handoff before apply, hard protections, one JSON doc for success/failure/partial application; cover init/update, branch/rev, conflicts, manifest, historical aliases; verify `alu s i --ni -d --deploy --no-release -o json`. Route: inline.
T7. [S9] Run fmt/clippy/tests, fix issues, and record evidence. Route: inline.

## Log

L1. User request (verbatim): "Implementa https://github.com/ailuracollective/cli/issues/11"

L2. Progress (not complete): explored codebase/issue/architecture. Created task doc. Added shared CLI input (`crates/standards/src/commands/inputs/adoption.rs`, S1/S2 skeleton) and application prepare/apply skeleton (`crates/standards/src/application/adoption.rs`, S3-S6 partial) and a draft PlannedCommand init adapter (`crates/standards/src/commands/init.rs`, not wired). Build still passes because new modules are not wired; old init/update raw adapters remain. Remaining: wire inputs module, finish decision resolution (interactive prompts incl. handoff/author/token/version-skip), fix simulation counts/conflicts reporting, create update command, register via typed/planned runtime and remove raw adapters, delete old engine/shared-adoption/init dir, satisfy JSON/partial-apply/handoff-before-apply semantics, add fake-port tests per S8/S9, run fmt/clippy/tests.

L3. Implemented path 1 (ports) + command migration. Added: `commands/inputs/adoption.rs` (shared input/aliases), `application/adoption.rs` (WorkspacePort/SourcePort + prepare/apply/plan), `infrastructure/adoption_gateway.rs` (FsWorkspace/GitHubSourcePort), `commands/init.rs`+`commands/update.rs` as PlannedCommand with port injection. Removed engine/raw init-update adapters/shared adoption. Verification (chat): cargo fmt; cargo test -p standards -q => 81 passed; cargo test -p cli-core -q => 42 passed; clippy -p standards --all-targets => 0 errors, warnings remain (large Err variant, minor). S8 covered by fake-port/command tests (dry-run no mutation, explicit false overrides config, plan equality by decisions, handoff content carried, init/update dry-run command path, acceptance-shape deploy/no-release dry-run, cancellation before apply, alias parsing). Still not literally covered: full CLI registry argv end-to-end with controlled source snapshot, conflict IO-partial JSON capture, hard protections/force-yes matrix, branch/rev/manifest integrated fixture, unknown-keys/comments preservation proof, Mode/persistence explicit note.

L4. Finished pending gaps (this session): fixed S4 violation by moving shared adoption command helpers/types to neutral `crates/standards/src/commands/shared/adoption_support.rs` (`AdoptionArgs`/`AdoptionHandoff`/`prepare_adoption`/`emit_handoff`/`command_error_from`); `update.rs` no longer imports from `init.rs`. Added tests: registry argv acceptance shape (`--ni -d --deploy --no-release`), historical aliases (`--clipboard`/`--no-handoff`) parsing end-to-end, update dry-run no-mutation command path, partial-apply failure emits one JSON failed document (`status=failed`, real `applied:false` report, reported error). Verification: `cargo fmt --all`; `cargo test -p standards --lib -q` => 73 passed; `cargo test -p standards -q` => 86 passed (4 suites). Clippy (`-p standards --all-targets`) has no new errors; remaining warnings are pre-existing/known (large Err variant, Default field assignment style). Still limited: no full registry end-to-end execution against a controlled snapshot, no conflict/force-yes/hard-protections matrix, no branch/rev manifest integration fixture, no explicit handoff-before-apply ordering test.

L5. Follow-up (requested "termina lo que puedas, e2e dejamelo a mi"): unified conflict JSON response to the same one-document envelope (`status=failed, report, error`) in init/update; added fake-port tests for conflict JSON one-doc with real state and for branch/rev source-kind resolution. Full registry end-to-end with controlled snapshot intentionally left to the user. Verification: `cargo fmt --all`; `cargo test -p standards -q` => 88 passed (4 suites).

L6. Added requested fixtures/tests (except e2e registry+snapshot controlled, left to user): integrated real fixture on disk for manifest+overrides+branch/rev source selection (`application/adoption.rs`); explicit handoff ordering test (prepare_handoff before apply, emit_handoff after) and force/yes matrix at command/auth/plan level with conflict-blocking (`commands/init.rs`). Verification: `cargo fmt --all`; `cargo test -p standards -q` => 91 passed (4 suites).
