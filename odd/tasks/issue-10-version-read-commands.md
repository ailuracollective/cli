# Issue #10 — Version and read-oriented Standards commands

## Specs
- S1: Remove `greet`, its tests and references. `greet fails as an unknown command`.
- S2: `version` command with alias `v`, supports `-o json`. `alu v -o json` → `{"name":"ailura","version":"<compiled>"}`. Root `-V/--version` uses the same compiled metadata source.
- S3: `list` alias `ls`, `show` alias `sh`, `versions` alias `v` within `standards`/`s`. JSON for list/show/versions. Compatible raw default for `show`.
- S4: `versions --remote`, `--download NUMBER|TAG`, `--refresh` requires download, `remote` conflicts with download; preserve `VersionsIntent`, offline/cache and directory behavior.
- S5: Group `--repo/-r`, `--branch/-b`, `--rev/--rv` with branch/rev mutually exclusive.
- S6: Domain flag aliases are optional, do not force two-letter aliases. Both binaries are equivalent. No direct output or legacy dispatch for migrated commands.

## Tasks
- T1 (S1,S2,S6): Remove greet (core + cli + tests) and add runtime `version` command (`v`) with JSON `{"name","version"}` from compiled metadata; keep root `-V/--version` same source. Route: inline.
- T2 (S3,S4,S5,S6): Migrate standards `list/show/versions` to typed runtime commands under a `standards` group aliased `s`, with shared scope args (`--repo/-r --branch/-b --rev/--rv`, branch/rev exclusive), preserve behavior/output/VersionsIntent, JSON+raw(show); keep init/update/lock/sync working via transitional adapters. Route: inline.
- T3 (S1-S6): Update/add tests (core/cli/standards) for acceptance criteria, run checks, and record evidence. Route: inline.

## Log
- L1 (user request, verbatim): "Implementa https://github.com/ailuracollective/cli/issues/10"
- L2 (delivery choice): Human answer unavailable in this session for ask-on-risk delivery question; using `feature-branch-chain` as recorded default and continuing.
- L3 (evidence): `cargo test` (workspace) pasó completo. `cargo test -p cli --test cli` cubre `v -o json`, alias `v`, `greet` como comando desconocido, alias `s`/`ls`/`sh`/`v` en help, flags de scope `-r/-b/--rev/--rv` y conflicto branch/rev. `crates/standards/tests/remote.rs` cubre parsing de `--repo/--branch/--rev/--rv`. Tests de `commands::artifacts` cubren JSON estructurado y salida raw/compatible de `show`; tests de `commands::versions` cubren local/remote/download/refresh/cache.
