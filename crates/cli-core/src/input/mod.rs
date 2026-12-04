pub mod aliases;
pub mod resolution;
pub mod schema;
pub mod validation;

pub use aliases::{AliasError, RESERVED_SHORT, is_combined_short, validate_alias};
pub use resolution::{
    Provenance, ResolvedValue, resolve_bool_precedence, resolve_boolean, resolve_text,
};
pub use schema::{Field, FieldType};
pub use validation::FieldError;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boolean_positive_and_negative_conflict() {
        let err = resolve_boolean(true, true, None).unwrap_err();
        assert!(matches!(err, FieldError::Conflict { .. }));
    }

    #[test]
    fn negative_flag_yields_false() {
        let (v, p) = resolve_boolean(false, true, Some(true)).unwrap();
        assert_eq!(v, Some(false));
        assert_eq!(p, Provenance::Explicit);
    }

    #[test]
    fn absence_preserves_recorded() {
        let (v, p) = resolve_boolean(false, false, Some(true)).unwrap();
        assert_eq!(v, Some(true));
        assert_eq!(p, Provenance::Absent);
    }

    #[test]
    fn reserved_alias_rejected() {
        assert!(validate_alias("-i", &[]).is_err());
        assert!(validate_alias("i", &[]).is_err());
    }

    #[test]
    fn combined_short_rejected() {
        assert!(validate_alias("-xy", &[]).is_err());
    }

    #[test]
    fn collision_with_canonical_rejected() {
        assert!(validate_alias("deploy", &["deploy"]).is_err());
    }

    #[test]
    fn field_builder_example() {
        let f = Field::boolean("deploy")
            .flag("deploy")
            .negative_flag("no-deploy")
            .prompt("Does this repository deploy?");
        assert_eq!(f.id, "deploy");
        assert_eq!(f.negative_flag, Some("no-deploy"));
    }

    #[test]
    fn secret_field_is_sensitive() {
        let f = Field::secret("token").prompt("Token?");
        assert!(f.sensitive);
        assert_eq!(f.field_type, FieldType::Secret);
    }

    #[test]
    fn alias_collision_with_reserved_v() {
        let err = validate_alias("-v", &[]).unwrap_err();
        assert!(matches!(err, AliasError::Reserved(_)));
    }

    #[test]
    fn precedence_flag_over_config_over_default() {
        let (v, p) = resolve_text(
            Some("flag".into()),
            Some("config".into()),
            Some("def".into()),
        );
        assert_eq!(v.as_deref(), Some("flag"));
        assert_eq!(p, Provenance::Explicit);
        let (v, p) = resolve_text(None, Some("config".into()), Some("def".into()));
        assert_eq!(v.as_deref(), Some("config"));
        assert_eq!(p, Provenance::Explicit);
        let (v, p) = resolve_text(None, None, Some("def".into()));
        assert_eq!(v.as_deref(), Some("def"));
        assert_eq!(p, Provenance::Absent);
    }

    #[test]
    fn bool_precedence_conflict_and_absence() {
        let err = resolve_bool_precedence(true, true, Some(false), Some(false)).unwrap_err();
        assert!(matches!(err, FieldError::Conflict { .. }));
        let (v, p) = resolve_bool_precedence(false, false, Some(true), Some(false)).unwrap();
        assert_eq!(v, Some(true));
        assert_eq!(p, Provenance::Explicit);
        let (v, p) = resolve_bool_precedence(false, false, None, Some(false)).unwrap();
        assert_eq!(v, Some(false));
        assert_eq!(p, Provenance::Absent);
    }
}
