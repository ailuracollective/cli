# Declarative manifests adoption

Track issue #3: adapt standards adoption to declarative manifests.
Source: https://github.com/ailuracollective/cli/issues/3

## Specs

S1. **Configuration and migration.** “Support the following repository files: - `.ailura/standards/manifest.toml` - `.ailura/standards/manifest.lock` - `.ailura/standards/overrides.toml` - `.github/labels.yml`”. “Migrate existing configurations from `.alu.standards.toml`, `ailura.standards.toml`, and legacy customization records without losing repository-specific decisions.” “Use the schemas defined by the Standards repository as the authoritative contract.”

S2. **`standards init`.** “Adopt standards using the new declarative configuration and generate the applicable artifacts.”

S3. **`standards sync`.** “Synchronize remote GitHub labels exclusively from the repository's final `.github/labels.yml`.”

S4. **`standards list` / `standards show`.** `list`: “List artifacts from the updated standards layout.” `show`: “Support the updated artifact paths.”

S5. **`standards versions`.** “Preserve existing version management and expose immutable revision information required by the lockfile.”

S6. **`standards update`.** “Update an existing adoption while preserving local configuration and authorized deviations.”

S7. **`standards lock`.** “Finalize the adoption record after implementation and required adaptations are completed.”

S8. **Label composition.** “Read canonical label definitions from `.ailura/standards/labels.toml` in the selected Standards revision.” “Apply authorized overrides.” “Preserve existing repository-specific label extensions.” “Detect collisions with canonical labels and reserved families.” “Generate the consolidated `.github/labels.yml`.” “Remove the label manifest from the verbatim artifact-copying mechanism.” “Separate local label composition from remote synchronization.” “Preserve existing remote synchronization safety controls.”

S9. **Minimal lockfile.** “Generate `manifest.lock` using the format defined by Standards.” “The lock must record only the schema version, resolved source version when applicable, immutable commit revision, and installed module identifiers.” “An incomplete adoption must not replace the previously installed lockfile.”

S10. **Implementation and handoff.** “Preserve interactive and non-interactive adoption.” “Provide structured JSON output suitable for future GitHub Actions integration, identifying applied changes, conflicts, pending adaptations, and the resolved source revision.” “Reuse the existing agent handoff mechanism and include only the instructions necessary to complete the remaining implementation.”

S11. **Acceptance criteria (verbatim):**
- “The CLI reads and writes the new TOML configuration files according to the authoritative Standards schemas.”
- “Legacy configurations can be migrated without losing existing adoption decisions or authorized customizations.”
- “Existing commands work with the new artifact layout.”
- “Initial adoption and subsequent updates reuse the same implementation engine.”
- “`.github/labels.yml` is generated from canonical definitions, authorized overrides, and existing local extensions.”
- “Repository-specific labels are preserved during repeated adoption and updates.”
- “Label collisions and unauthorized deviations are reported without silently overwriting local configuration.”
- “`standards init` and `standards update` do not mutate remote GitHub labels.”
- “`standards sync` uses the final local YAML manifest without downloading newer canonical definitions or recomputing overrides.”
- “Existing remote label deletion safeguards remain effective.”
- “The minimal lockfile records the exact implemented revision and is not finalized while required adaptations remain unresolved.”
- “Non-interactive implementation supports structured JSON output without requiring terminal interaction.”
- “Dry runs do not modify local files or remote resources.”
- “Repeated execution with equivalent inputs does not introduce unnecessary changes.”
- “Existing and new tests pass, including migration, label composition, version resolution, lock generation, and conflict handling.”
- “CLI documentation and command help reflect the updated behavior.”

S12. **Constraints / non-goals (verbatim):** “Extend the existing Rust workspace and `standards` crate rather than creating a separate implementation.” “Preserve repository-specific configuration unless an explicitly authorized operation changes it.” “Do not distribute the internal Standards contract validator.” “Keep implementation independent from comprehensive project verification.” “Do not store credentials in manifests or lockfiles.” “Use the existing Standards artifacts; the complete modular standards catalog is not a prerequisite for this issue.” Non-goals: “Complete modular standards catalog.” “New GitHub Actions or workflows.” “Automatic standards distribution.” “Direct AI provider integration.” “Automated issue or pull-request creation.” “Precompiled binary distribution.” “Advanced drift detection, artifact checksums, or compliance auditing.” “Automatic remote label synchronization during adoption or updates.”

## Tasks

| ID | Specs | Route | Commit | Task |
|---|---|---|---|---|
| T1 | S1,S5,S9,S11,S12 | inline |  | Add manifest/lock/overrides data model, parsing, deterministic lock formatting, and version revision exposure needed by lockfile. |
| T2 | S1,S8,S11,S12 | inline |  | Implement label composition: read canonical `.ailura/standards/labels.toml`, apply authorized overrides, preserve repo extensions, collision/reserved-family checks, generate consolidated `.github/labels.yml`; remove label manifest from verbatim copy. |
| T3 | S1,S2,S6,S7,S9,S10,S11 | inline |  | Refactor init into shared adoption engine; add update and lock commands, JSON output, dry-run/idempotence, pending-adaptation/lock finalization rules, handoff reuse. |
| T4 | S3,S4,S5,S8,S11 | inline |  | Update sync/list/show/versions for new layout and sync-from-final-local-yaml-only behavior; preserve sync safety. |
| T5 | S1,S11,S12 | inline |  | Legacy migration from `.alu.standards.toml`, `ailura.standards.toml`, and legacy customization records; keep repo decisions/customizations. |
| T6 | S11,S12 | inline |  | Tests, docs, command help updates; verify acceptance criteria. |

## Log

- L1: User request (verbatim): "https://github.com/ailuracollective/cli/issues/3" followed by "Resuelve en issue\nTe trabaste, continua"
- L2: Explorer map captured (subagent gentle-ai-explore task mx8lt41m-1-bgem). Key findings: CLI has list/show/versions/init/sync only; legacy config .alu.standards.toml/ailura.standards.toml via toml_edit; labels parsed from YAML manifest in snapshot, sync composes remote from snapshot+local .github/standards.local.yml; labels.yml is currently Gate::Always+Handling::Verbatim in catalog; provision resolves immutable commit but resolve::snapshot returns (Snapshot, String ref) not commit; no manifest/lock/overrides/types/JSON output/update/lock commands exist. Standards repo contract refs: ailuracollective/standards#42, #44; adoption-manifest.md defines manifest.toml/manifest.lock schemas.
