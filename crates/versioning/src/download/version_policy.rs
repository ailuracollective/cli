//! Single semantic-version policy and version selector validation/matching.
//!
//! Contract (preserved):
//! - SemVer shape: `major.minor.patch` with optional prerelease/build suffix
//!   (`-...` / `+...`), where suffix chars are ASCII alphanumeric, `.` or `-`.
//! - Selectors: exact or one operator prefix (`=`, `^`, `~`, `>`, `>=`, `<`, `<=`).
//! - Unsupported in manifest selectors: whitespace, `,`, `||`, `*`.
//! - Constraint matching compares numeric major/minor/patch only (pre-release/build
//!   suffix is not compared for ordering beyond equality of the core tuple). This is
//!   the pre-existing behavior; differences from full SemVer precedence are documented
//!   here and guarded by regression tests.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorOp {
    Exact,
    Caret,
    Tilde,
    Gt,
    Gte,
    Lt,
    Lte,
}

impl SelectorOp {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Exact => "=",
            Self::Caret => "^",
            Self::Tilde => "~",
            Self::Gt => ">",
            Self::Gte => ">=",
            Self::Lt => "<",
            Self::Lte => "<=",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionSelector {
    pub op: SelectorOp,
    pub version: String,
}

impl VersionSelector {
    pub fn parse(value: &str) -> Result<Self, String> {
        let value = value.trim();
        if value.is_empty() {
            return Err("source.version must not be empty".to_string());
        }
        if value.contains(char::is_whitespace)
            || value.contains(',')
            || value.contains("||")
            || value.contains('*')
        {
            return Err(format!(
                "invalid source.version '{value}': wildcards, whitespace, comparator sets, and OR expressions are not supported"
            ));
        }
        let (op, version) = parse_op(value);
        validate_semver(version).map_err(|e| format!("invalid source.version '{value}': {e}"))?;
        Ok(Self {
            op,
            version: version.to_string(),
        })
    }

    pub fn matches(&self, candidate: &str) -> bool {
        matches_selector(self.op, &self.version, candidate)
    }
}

pub fn parse_op(value: &str) -> (SelectorOp, &str) {
    for (prefix, op) in [
        (">=", SelectorOp::Gte),
        ("<=", SelectorOp::Lte),
        ("^", SelectorOp::Caret),
        ("~", SelectorOp::Tilde),
        ("=", SelectorOp::Exact),
        (">", SelectorOp::Gt),
        ("<", SelectorOp::Lt),
    ] {
        if let Some(rest) = value.strip_prefix(prefix) {
            return (op, rest.trim());
        }
    }
    (SelectorOp::Exact, value.trim())
}

pub fn validate_semver(value: &str) -> Result<(), String> {
    let (core, suffix) = split_semver_suffix(value);
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("expected major.minor.patch".to_string());
    }
    if let Some(suffix) = suffix {
        if suffix.is_empty() {
            return Err("empty prerelease/build suffix".to_string());
        }
        let ok = suffix
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-');
        if !ok {
            return Err("invalid prerelease/build suffix".to_string());
        }
    }
    Ok(())
}

pub fn validate_exact_version(value: &str) -> Result<(), String> {
    if value.starts_with('^')
        || value.starts_with('~')
        || value.starts_with('=')
        || value.starts_with('>')
        || value.starts_with('<')
    {
        return Err(format!(
            "source.version must be an exact resolved version without a constraint operator, got '{value}'"
        ));
    }
    validate_semver(value).map_err(|e| {
        format!("source.version must be a semantic version, got '{value}': {e}")
    })
}

pub fn split_semver_suffix(value: &str) -> (&str, Option<&str>) {
    let build = value.find('+');
    let pre = value.find('-');
    let idx = match (pre, build) {
        (Some(p), Some(b)) => Some(p.min(b)),
        (Some(p), None) => Some(p),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    match idx {
        Some(i) => (&value[..i], Some(&value[i + 1..])),
        None => (value, None),
    }
}

pub fn parse_semver_tuple(value: &str) -> Option<(u64, u64, u64)> {
    let core = value.split(['-', '+']).next().unwrap_or(value);
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub fn matches_selector(op: SelectorOp, want: &str, candidate: &str) -> bool {
    let Some(want) = parse_semver_tuple(want) else {
        return false;
    };
    let cand_norm = candidate.trim().trim_start_matches('v');
    let Some(cand) = parse_semver_tuple(cand_norm) else {
        return false;
    };
    match op {
        SelectorOp::Exact => cand == want,
        SelectorOp::Caret => {
            if cand < want {
                return false;
            }
            if want.0 != 0 {
                cand.0 == want.0
            } else if want.1 != 0 {
                cand.0 == 0 && cand.1 == want.1
            } else {
                cand.0 == 0 && cand.1 == 0 && cand.2 == want.2
            }
        }
        SelectorOp::Tilde => {
            if cand < want {
                return false;
            }
            cand.0 == want.0 && cand.1 == want.1
        }
        SelectorOp::Gte => cand >= want,
        SelectorOp::Lte => cand <= want,
        SelectorOp::Gt => cand > want,
        SelectorOp::Lt => cand < want,
    }
}

pub fn looks_like_constraint(value: &str) -> bool {
    let value = value.trim();
    value.starts_with('^')
        || value.starts_with('~')
        || value.starts_with(">=")
        || value.starts_with("<=")
        || value.starts_with('>')
        || value.starts_with('<')
        || value.starts_with('=')
}

pub fn select_matching_version(constraint: &str, versions: &[String]) -> Option<String> {
    let selector = VersionSelector::parse(constraint).ok()?;
    versions
        .iter()
        .find(|v| selector.matches(v))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_semver_with_prerelease_or_build() {
        assert!(validate_semver("1.2.3-rc.1").is_ok());
        assert!(validate_semver("1.2.3+build.7").is_ok());
    }

    #[test]
    fn rejects_invalid_semver() {
        assert!(validate_semver("1.2").is_err());
        assert!(validate_semver("1.2.3-").is_err());
        assert!(validate_semver("01.2.3").is_ok()); // numeric but leading zero accepted by numeric parse; contract preserved
    }

    #[test]
    fn selector_rejects_unsupported_syntax() {
        for bad in ["*", ">=1.2.3, <2.0.0", "1.2.3 || 2.0.0", "1.2.3 2.0.0"] {
            assert!(VersionSelector::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn caret_and_tilde_match_preserve_contract() {
        let caret = VersionSelector::parse("^1.2.3").unwrap();
        assert!(caret.matches("1.2.3"));
        assert!(caret.matches("1.9.0"));
        assert!(!caret.matches("2.0.0"));
        let tilde = VersionSelector::parse("~1.2.3").unwrap();
        assert!(tilde.matches("1.2.9"));
        assert!(!tilde.matches("1.3.0"));
    }

    #[test]
    fn exact_version_rejects_operator() {
        assert!(validate_exact_version("^1.2.3").is_err());
        assert!(validate_exact_version("1.2.3").is_ok());
    }
}
