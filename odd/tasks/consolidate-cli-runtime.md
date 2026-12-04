# Consolidate CLI runtime into an independent command framework

Issue: https://github.com/ailuracollective/cli/issues/21 (part of #5, blocked by #20)

## Specs

S1. (verbatim) "Rename crates/core to crates/cli-core, package and imports consistently (avoid shadowing Rust core); update workspace manifests/lockfile and consumers. Existing content module may survive temporarily only until infrastructure migration; document exception, do not expand it."

S2. (verbatim) "Split runtime/command.rs by responsibility: command/{contract,metadata,capabilities,context}; registry/{group,validation}; execution/{pipeline,authorization,planning,outcome}; error.rs. Split args.rs into input/{schema,resolution,validation,aliases}; output into {format,render,envelope}; prompt into interaction ports and adapters/{clap,inquire,clipboard}. Do not create empty files. lib.rs exports only deliberate framework API."

S3. (verbatim) "One common command metadata/input/output contract; immediate and planned execution are two strategies of the same pipeline. Illustrative API: Command defines Input, Output, metadata, capabilities; Executable::execute or Planned::{prepare,apply,simulate} returns typed results. Avoid duplicate metadata, output/error routing and authorization logic. Do not add dynamic plugins, proc macros, mandatory async or generic DI container."

S4. (verbatim) "One field specification per argument: canonical ID, type, CLI spelling, aliases, default, validation, dependencies, optional prompt. Generate Clap arguments or use a typed Clap definition as authoritative, but never independently duplicate definitions. Preserve tri-state booleans, explicit false, precedence explicit flag > env/config > prompt/default as defined in #5; prompt only unresolved/editable fields. No hidden fallback that overwrites explicit flags."

S5. (verbatim) "Capabilities determine available flags, including global help/version/output and opt-in interactive/non-interactive, dry-run, yes, force, verbose. Check inherited alias collisions, canonical names, optional aliases, --ni long alias and POSIX short grouping; do not require aliases everywhere. No implicit prompt in JSON or no-TTY mode; explicit interactive requires TTY, diagnostics not stdout. Inject terminal state, prompter, clipboard and writers; actual defaults wired once and fake services supported."

S6. (verbatim) "Lifecycle: parse -> resolve -> validate -> prepare immutable plan (where applicable) -> hard protection -> authorization -> execute or simulate -> typed outcome -> render exactly once -> exit. Simulation bypasses mutation authorization, never calls apply; force cannot bypass hard protection or confirmation, only explicit domain-authorized override. Handoff selection before mutation and emission after; failure after apply retains actual applied result in one structured outcome. Preserve raw bytes for show."

S7. (verbatim) "Never emit stdout from planning/apply callbacks; simulation must return a serializable output. JSON success/error/cancel/partial-apply is one valid document; diagnostics go stderr. Error code/exit mapping centrally enforced, preserving #5 contract. Handle parse errors with -o json/--output=json, aliases and -- terminator correctly."

S8. (verbatim) "Separate application-owned Version and builtin_registry from generic framework contracts; #24 owns the final move into CLI and registration of application Version. Keep a compiling temporary registration only until #24. CLI Core must not know Ailura version/name in the final state. Transitional raw registration allowed only for four legacy commands until #11/#12; forbid adding new raw registrations."

S9. (verbatim) "No regression in #6–#10 tests; both binaries continue to build." Acceptance: "cargo metadata shows renamed core with no dependency on Standards; build/test independently and no default features of CLI." "Dry-run calls prepare once and apply zero times; confirmation before mutation; same plan passed to apply; no raw or human text in JSON output."

## Tasks

| ID | Specs | Route | Commit | Task |
|---|---|---|---|---|
| T1 | S1,S8,S9 | inline |  | Rename crate core -> cli-core (dir/package/lib name), update workspace manifests/imports/lockfile/consumers; move app-owned builtin_registry/run(greet+ailura name) out of cli-core into cli composition root; cli-core must not know ailura name/version. Keep binaries building. |
| T2 | S2,S3,S5,S6,S7 | inline |  | Split command.rs/planned.rs/args.rs/output.rs/prompt.rs into the required module layout (command/, registry/, execution/, input/, output/, interaction/, adapters/, error.rs); wire lib.rs deliberate exports; no empty files. |
| T3 | S3,S6,S7 | inline |  | Unify immediate+planned into one pipeline/lifecycle (parse->resolve->validate->prepare->authorize->execute/simulate->typed outcome->render once->exit); simulation returns serializable output (no stdout from planning/apply callbacks); structured outcome for post-apply handoff failure; JSON one document. |
| T4 | S4,S5 | inline |  | Consolidate field/arg spec (single source of truth, alias/collision/--ni/POSIX grouping checks, tri-state/precedence) and capability-driven flags (including global help/version/output and opt-in interactive/non-interactive/dry-run/yes/force/verbose); no implicit prompt in JSON/no-TTY; explicit interactive requires TTY; diagnostics not stdout. |
| T5 | S9 | inline |  | Add/adjust tests per acceptance criteria (immediate+planned same pipeline, JSON one doc incl post-apply handoff failure & simulation, flag/prompt parity/absent-vs-false/alias collisions/unsupported capability flags, dry-run prepare once/apply zero/confirmation before mutation/same plan/no raw-human text in JSON). Run fmt/clippy/tests; confirm both binaries build. |

## Log

- L1: User request (verbatim): "Implementa https://github.com/ailuracollective/cli/issues/21"
- L2: Context: branch `SiddharthaGF/monkfish` in fork of ailuracollective/cli. Issue #20 is CLOSED (blocker cleared). #5 is OPEN. Existing odd/tasks show partial #6/#7/#8 work. Current code layout differs from issue text (no runtime/ dir; command.rs is flat at crates/core/src/command.rs, 980 lines). Will preserve #6-#10 behavior and both binaries.

- L3: T1 hecho: `crates/core` renombrado a `crates/cli-core` (pkg `cli-core`, lib `cli_core`), manifests/imports actualizados, `builtin_registry/run/greet` sacados del framework al CLI. `cargo test --workspace` y build pasan.
- L4: T2 (estructura) hecho: split a `command/{contract,metadata,capabilities,context}`, `registry/{group,validation}`, `execution/{pipeline,authorization,planning,outcome}`, `error.rs`, `input/{schema,resolution,validation,aliases}`, `output/{format,render,envelope}`, `interaction/` + `adapters/{clap,inquire,clipboard}`; exports deliberados en `lib.rs`.
- L5: T3/T5 parcial: `PlannedCommand` simula con salida serializable (`simulate()`), `run_planned` no escribe stdout; render centralizado; handoff failure post-apply emite un solo JSON (`status=result/error`). Guard: no prompt implícito en JSON/no-TTY. Tests nuevos `crates/cli-core/tests/json_outcomes.rs` (5) verdes. `cargo fmt --all`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` verdes.
- L6: T4/T5 avanzados y verificados: flags globales `-v/--verbose`, `-i/--interactive`, `--non-interactive/--ni` en registry; conflicto interactive/non-interactive rechazado; `--interactive` exige TTY; JSON/no-TTY no prompt en confirmación planificada. Tests: `json_outcomes` (8) cubre simulación JSON 1 doc, handoff failure 1 doc, dry-run sin apply/confirm, JSON sin prompt, capability no soportada, conflicto -i/--ni, --interactive requiere TTY; `registry_validation` cubre colisión alias/nombre. `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace` verdes.
- L7: Nota residual: falta exponer/validar por capability de forma total para todos los flags globales en cada comando (dry-run/yes/force ya validados en planned; verbose/interactive/non-interactive globales agregados), y ampliar matriz end-to-end con comandos planificados reales de standards cuando migren (#11/#12).
- L8: Cierre pedido por usuario ("Termina lo que falta de la issue"): agregada validación de alias globales reservados (`ni`, `interactive`, `non-interactive`, etc.) en registry + test `reserved_global_alias_is_rejected`; verificación final verde (`cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -D warnings`, `cargo test --workspace`). `cargo metadata` confirma `cli-core` sin dependencia a `standards`. Queda fuera por alcance #11/#12: migración de comandos standards a PlannedCommand end-to-end.
