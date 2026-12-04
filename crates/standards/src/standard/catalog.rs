use crate::standard::adoption::Adoption;

/// The only enforcing artifact; installed only when the gate is enabled.
pub const POLICY: &str = ".github/workflows/policy.yml";

/// Generated from the answered owners, never copied from the standard.
pub const CODEOWNERS: &str = ".github/CODEOWNERS";

pub const CONVENTIONS: &str = ".agents/organization-conventions.md";

/// How a path reaches the target.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Handling {
    Verbatim,
    /// Copied, then the inputs the adopter must own are rewritten.
    PatchPolicy,
}

/// When a path is installed at all.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Gate {
    Always,
    Policy,
    Conventions,
}

pub(crate) struct Artifact {
    pub path: &'static str,
    pub dir: bool,
    pub gate: Gate,
    pub handling: Handling,
}

/// The composition of the standard, and the single list of installable paths.
///
/// `.github/workflows/` appears only as [`POLICY`]: `ci.yml` and `release.yml`
/// are templates with TODOs, not artifacts. `CODEOWNERS` is absent on purpose,
/// because the source's owners must never reach another repository.
///
/// The CODEOWNERS patterns are derived from this table, so an artifact added
/// here is owned automatically instead of silently missing.
pub(crate) const ARTIFACTS: &[Artifact] = &[
    Artifact {
        path: ".github/CONTRACT.yml",
        dir: false,
        gate: Gate::Always,
        handling: Handling::Verbatim,
    },
    Artifact {
        path: ".github/ISSUE_STANDARD.md",
        dir: false,
        gate: Gate::Always,
        handling: Handling::Verbatim,
    },
    Artifact {
        path: ".github/ISSUE_TEMPLATE",
        dir: true,
        gate: Gate::Always,
        handling: Handling::Verbatim,
    },
    Artifact {
        path: ".github/PULL_REQUEST_TEMPLATE",
        dir: true,
        gate: Gate::Always,
        handling: Handling::Verbatim,
    },
    Artifact {
        path: POLICY,
        dir: false,
        gate: Gate::Policy,
        handling: Handling::PatchPolicy,
    },
    Artifact {
        path: CONVENTIONS,
        dir: false,
        gate: Gate::Conventions,
        handling: Handling::Verbatim,
    },
];

/// Whether the adoption asks for this artifact at all.
pub(crate) fn installed(artifact: &Artifact, adoption: &Adoption) -> bool {
    match artifact.gate {
        Gate::Always => true,
        Gate::Policy => adoption.policy,
        Gate::Conventions => adoption.conventions,
    }
}
