use crate::Error;

/// Splits a comma-separated owner list, trimming blanks.
pub fn split(raw: &str) -> Vec<String> {
    raw.split(',')
        .map(str::trim)
        .filter(|owner| !owner.is_empty())
        .map(str::to_string)
        .collect()
}

/// Rejects owners GitHub would silently drop.
///
/// GitHub drops an owner it cannot resolve without saying so, so a typo here
/// would produce a CODEOWNERS that reviews nothing.
pub fn validate(owners: &[String]) -> Result<(), Error> {
    if owners.is_empty() {
        return Err(Error::Owners {
            owner: String::new(),
        });
    }

    for owner in owners {
        let valid = owner.starts_with('@') || owner.contains('@');
        if !valid {
            return Err(Error::Owners {
                owner: owner.clone(),
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{split, validate};

    #[test]
    fn owners_are_split_and_trimmed() {
        assert_eq!(
            split(" @a, @b ,, @c "),
            vec!["@a".to_string(), "@b".to_string(), "@c".to_string()]
        );
        assert!(split("  ,  ").is_empty());
    }

    #[test]
    fn an_owner_without_a_handle_is_rejected() {
        let err = validate(&["acme/core".to_string()]).expect_err("must be rejected");
        assert!(err.to_string().contains("acme/core"), "{err}");
        assert!(validate(&["@acme/core".to_string(), "bot@acme.dev".to_string()]).is_ok());
        assert!(validate(&[]).is_err());
    }
}
