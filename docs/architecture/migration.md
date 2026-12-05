# Standards command migration contract (#24)

Defines the remaining handoff API and ownership for Standards command migrations
on the post-#26/#27/#28/#29 workspace layout.

## Ownership

- #24: CLI composition/bootstrap, typed `list`/`show`/`versions` command shape,
  inspection/sources application boundaries, and this handoff contract.
- #11: implement and register `init` and `update` (adoption prepare/apply).
- #12: implement and register `lock` and `sync` (lock/sync prepare/apply).

No command migration is implemented twice. #11/#12 consume these interfaces; they
do not add competing use cases or duplicate label composition.

## CLI composition

- `crates/cli/src/bin/{ailura,alu}.rs` stay minimal.
- `crates/cli/src/lib.rs` / bootstrap composes the `cli_core::Registry`.
- Root `version` (`v`) reports application name/version.
- Standards is registered through one exported standards registration function;
  CLI has no per-command Standards request/arg/match/domain logic.

## Typed commands (migrated)

`list` (`ls`), `show` (`sh`), `versions` (`v`) execute via the common runtime.
Inspection/listing/download orchestration lives in application use cases; command
handlers map CLI input to use-case input and render typed output.

## #11/#12 handoff interfaces

Application interfaces (owner #24, implementation #11/#12):

- Adoption (init/update, #11): `AdoptionUseCase::prepare(input) -> AdoptionPlan`,
  `AdoptionUseCase::apply(plan) -> AdoptionReport`. Prepare is read-only.
- Lock (#12): `LockUseCase::prepare(input) -> LockPlan`,
  `LockUseCase::apply(plan, dry_run) -> LockReport`.
- Sync (#12): `SyncUseCase::prepare(input) -> SyncPlan`,
  `SyncUseCase::apply(plan, dry_run) -> SyncReport`.

Inputs/plans/reports use #22 domain models (`ailura_standard` / standards domain
types) and #23 ports (`application::ports`, cache/source abstractions). No
`Store::open`, `GitHub::new`, `std::fs`, `git`/`gh`, `InquirePrompter`,
stdout/stderr, or env access from application or thin command handlers.

## Temporary #11/#12 adapters

Existing init/update/lock/sync raw adapters may remain inside Standards until
#11/#12 migrate them; they must not be copied to CLI and are labeled with
removal owner.
