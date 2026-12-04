# Standardize output rendering, diagnostics and command errors

Track issue #8 (part of #5).
Source: https://github.com/ailuracollective/cli/issues/8

## Specs

S1. **Context/goal (verbatim).** "Handlers write text directly; the CLI has no JSON output. Part of #5. Blocked by: #6" / "Typed results and centralized rendering."

S2. **Output contract (verbatim scope).** "Human output by default, opt-in JSON with Serialize checked at registration, opt-in raw for show with compatible default behavior; -o/--output human|json|raw exposes only supported formats; stdout contains only results, stderr contains diagnostics/progress/prompts; typed errors with stable codes and exit-code mapping (0 success, 2 invalid usage, others documented without breaking existing behavior); runtime JSON errors use a documented schema without secrets; root help/version preserve Clap semantics; verbose -v only where supported; injectable streams."

S3. **Acceptance (verbatim).** "JSON parses as a single document without ANSI or extra text; errors return nonzero status and stable structure; raw preserves historical bytes/normalization; tests cover streams, errors, serialization, help and invalid formats. Example: `#[derive(Serialize)] struct ListOutput { repository: String, revision: String, artifacts: Vec<Artifact> }`."

S4. **Constraints (verbatim).** "Follow the overall contract in #5 and .github/CONTRACT.yml. Do not introduce unapproved domain changes or Factory dependencies. API examples are illustrative and must be validated with Rust/Clap."

## Tasks

| ID | Specs | Route | Commit | Task |
|---|---|---|---|---|
| T1 | S1,S2,S4 | inline |  | Add core output/error infrastructure: OutputFormat (-o/--output human|json|raw), typed CommandError with stable code+exit mapping, JSON error schema, output/render contract with Serialize-checked JSON support, injectable streams preserved, verbose capability guard, root help/version clap semantics preserved. |
| T2 | S1,S2,S3,S4 | inline |  | Migrate registered commands to typed results/rendering: greet + standards list/show/versions/init/update/lock/sync; raw mode for show only with compatible bytes/normalization; stdout results only, stderr diagnostics. |
| T3 | S2,S3,S4 | inline |  | Tests: JSON single-document/no ANSI/extra text, JSON error structure/nonzero exit, raw show historical bytes/normalization, invalid format rejected, streams separation, help/version semantics, registration/format support. |

## Log

- L1: User request (verbatim): "resuelve e implementa esta issue https://github.com/ailuracollective/cli/issues/8\nresuelve e implementa esta issue https://github.com/ailuracollective/cli/issues/8\nresuelve e implementa esta issue https://github.com/ailuracollective/cli/issues/8"
- L2: Delivery choice (no human can answer in this session): feature-branch-chain recorded for PR delivery; no question asked.
- L3: Exploration fallback: configured gentle-ai-explore subagent failed 3 times with quota; parent performed bounded read-only inspection (issue/contract/task docs, core/cli/standards source and tests).

- L4: Implementación inline (explorer subagent no disponible por cuota; fallback en padre). Core: `OutputFormat` (human/json/raw), `RenderOutput` + `Serialize` en el contrato de comando, `CommandError` tipado con `code/message/exit_code` y esquema JSON `{"error":{"code","message"}}`, `-o/--output` global con validación por comando, render centralizado, streams inyectables preservados. CLI: standards registrado con formatos soportados y validación por subcomando (raw solo `show`). Standards: errores con `code()`/`to_command_error()`, list/show/versions/init/update/lock/sync emiten resultado JSON estructurado; `show` raw conserva bytes/normalización histórica. Sin commit (no solicitado). Pruebas: `cargo test --workspace` y `cargo test -p core --no-default-features` en verde; `cargo clippy --workspace --all-targets -- -D warnings` en verde.
