# Core command contract and composition root

Track issue #6 (part of #5): establish the core command contract and composition root.
Source: https://github.com/ailuracollective/cli/issues/6

## Specs

S1. **Core contract (verbatim scope/goal).** “Contrato tipado único y composición en CLI.” “Invertir dependencias y mover features de composición a CLI; preservar alu/ailura y compilación sin Standards. Metadata, Input, Output, CommandResult, contexto con servicios explícitos, registro estático de grupos y comandos heterogéneos mediante adaptadores tipados; no DI dinámica. Un único runtime; planned commands no implementan execute ficticio ni duplican pipeline. Mantener transición compilable hasta migración.” API orientativa (no imponer nombres internos si existe alternativa equivalente compilable): `trait Command { type Input; type Output; fn metadata() -> CommandMetadata; fn execute(&self, input: Self::Input, ctx: &CommandContext) -> CommandResult<Self::Output>; }`

S2. **Composition root (verbatim).** “CLI registra módulos, ambos binarios llaman misma función.” “Core no importa Standards...” (from acceptance). “Preservar alu/ailura...”

S3. **Registration and dispatch behavior (verbatim acceptance).** “... comando mínimo registrado sin alias; errores de registro claros; tests de dispatch y help.”

S4. **Build/test acceptance (verbatim).** “Core no importa Standards; cargo test workspace y sin feature; ...”

S5. **Constraints (verbatim).** “Respetar el contrato global de #5 y .github/CONTRACT.yml. No introducir cambios de dominio no acordados ni dependencias de Factory. Los ejemplos de API son orientativos y deben validarse con Rust/Clap.”

## Tasks

| ID | Specs | Route | Commit | Task |
|---|---|---|---|---|
| T1 | S1,S3,S4,S5 | inline | 3d2a207, d38d646, 036253e | Define core contract types (metadata/context/result/command trait) and static registry/runtime with typed adapters, clear registration errors, and single dispatch pipeline; register `greet` as minimal command with no alias. |
| T2 | S1,S2,S4,S5 | inline | 3d2a207, d38d646, 036253e | Move composition to CLI: both binaries call same CLI/core entry function; remove core->standards dependency/feature; register standards module via typed adapter preserving current behavior (transitional, no fictitious execute). |
| T3 | S3,S4,S5 | inline | 3d2a207, d38d646, 036253e | Add/adjust tests for dispatch/help/registration errors/no-alias minimal command; verify `cargo test --workspace` and `cargo test -p core --no-default-features`; confirm acceptance criteria. |

## Log

- L1: User request (verbatim): "https://github.com/ailuracollective/cli/issues/6" followed by "Adelante"
- L2: Explorer map captured (subagent gentle-ai-explore task mx96ull0-1-7gzr). Key findings: core owns clap parsing/dispatch and feature-gates `standards::Group` (`crates/core/src/cli.rs`, `crates/core/src/commands/mod.rs`); core depends optionally on standards (`crates/core/Cargo.toml` feature `standards`); cli forwards feature and binaries call `ailura_core::run()` only (`crates/cli/src/bin/*.rs`); standards owns clap args/dispatch and composes services internally; no registry/trait/metadata/typed adapters/registration errors exist; greet is enum-mounted, no aliases repo-wide; tests cover core run_with help/version/greet/standards feature visibility only.
- L5: PR opened: https://github.com/ailuracollective/cli/pull/14 (head SiddharthaGF/shovelnose -> master). CI `check` (fmt, clippy -D warnings, cargo test --workspace) passes. PR policy remains red only on "Issue #6 does not carry 'status:ready'", a maintainer review gate: issue #5 constraints forbid marking ready without review, so the label was not flipped. Added `type:improvement` label to the PR. Native review lineage review-8ac2bcf68d3b0ebd is still `reviewing` and blocked: no model configured for `review-risk` in the Gentle AI routing config.
