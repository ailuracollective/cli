# Centralize argument schemas, optional aliases and interactive resolution

Track issue #7 (part of #5).
Source: https://github.com/ailuracollective/cli/issues/7

## Specs

S1. One source of truth per decision: Field ID, type, description, flag or positional, optional alias, default, required, dependencies, validation, secret flag, optional prompt; explicit flag over env or config over editable default or prompt; distinguish absence versus false. TTY auto, interactive flag, non-interactive flag mutually exclusive; JSON no implicit interaction; no TTY fails if required decisions missing; cancellation before mutation. inquire only Core adapter. Text, confirm, select, multiselect, path, secret as needed.

S2. Optional aliases in groups, commands, flags; prefer one letter, two only justified; no mandatory abbreviations. Reserve h,V,o,i,ni,d,y,f,v; collisions against canonical, inherited, reserved; visible help for public aliases; hidden historical allowed; canonical IDs in errors. Combined short flag is not alias for two letters.

S3. Init and Sync resolve flags and prompts equivalently. Boolean negative flag and answer No produce identical false; absence preserves config; positive and negative conflict rejected; commands without valid aliases; interactive and non-interactive conflict; no TTY never blocks; tests for alias, precedence, validation, cancellation, secrets.

S4. Constraints: respect global contract #5 and CONTRACT.yml. No unagreed domain changes, no Factory deps. Examples orientative, validate with Rust and Clap.

## Tasks

| ID | Specs | Route | Commit | Task |
|---|---|---|---|---|
| T1 | S1,S2,S4 | inline | 796ff84 | Add core args module: Field builder, value provenance, resolution pipeline, reserved alias registry, collision validation. |
| T2 | S1,S3,S4 | inline | 27dfb9f | Add inquire adapter in core, trait based fakable prompts, TTY auto, interactive switches, cancellation. |
| T3 | S1,S3,S4 | inline | 19f0983,eb1c436,f90df77,e51ff44 | Migrate standards init to schema driven fields; absence versus false; precedence. |
| T4 | S1,S3,S4 | inline | 19f0983,f90df77,e51ff44 | Migrate standards sync decisions to schema driven resolution. |
| T5 | S2,S3,S4 | inline | 796ff84,19f0983,f90df77,e51ff44 | Add justified aliases, reserve short flags, visible and hidden help, collision tests. |
| T6 | S3,S4 | inline | 19f0983,eb1c436,f90df77,e51ff44 | Tests for alias, precedence, validation, cancellation, secret handling, no TTY. |

## Log

- L1: User request (verbatim): "resuelve este issue https://github.com/ailuracollective/cli/issues/7"
- L2: Slice boundary: core schema+prompt base committed (796ff84,27dfb9f) before standards migration; continuing as next slice on same branch.
- L3: Delivery choice (no human asked): feature-branch-chain recorded for PR delivery.
- L4: Continued: added precedence resolver in core, wired boolean fold, added tests for precedence/cancellation/no-TTY/alias/secret-field/conflicts. Remaining gap: full clap-from-schema generation and generic env wiring where applicable.
- L5: Added canonical init/sync field schema registries (source-of-truth lists) with collision tests. Remaining gap: clap arg generation fully derived from schema + env wiring uniform across all commands.
- L6: Migrated init/update/sync clap Args/FromArgMatches to schema-owned augment/from_arg_matches (single source for flag surface/aliases/conflicts/help). All workspace tests green.
