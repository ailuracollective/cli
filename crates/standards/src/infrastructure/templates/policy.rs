use crate::Error;
use crate::domain::adoption::AdoptionManifest as Adoption;

/// Rewrites the inputs a repository must own instead of the source's.
pub fn patch(text: &str, adoption: &Adoption) -> Result<String, Error> {
    let mut found_enabled = false;
    let mut found_author = false;
    let mut found_token = false;
    let mut patched = String::with_capacity(text.len() + 64);

    for line in text.lines() {
        let mut current = line.to_string();

        if let Some(replaced) = replace_value(
            line,
            "enable-status-comment",
            if adoption.status_comment {
                "true"
            } else {
                "false"
            },
        ) {
            found_enabled = true;
            current = replaced;
        } else if adoption.status_comment {
            if let Some(replaced) = replace_value(line, "comment-author", &adoption.comment_author)
            {
                found_author = true;
                current = replaced;
            } else if let Some(replaced) =
                replace_value(line, "comment-token", &token_ref(&adoption.comment_token))
            {
                found_token = true;
                current = replaced;
            }
        }

        patched.push_str(&current);
        patched.push('\n');
    }

    let missing = [
        (!found_enabled).then_some("enable-status-comment"),
        (adoption.status_comment && !found_author).then_some("comment-author"),
        (adoption.status_comment && !found_token).then_some("comment-token"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>();

    if !missing.is_empty() {
        return Err(Error::PolicyShape {
            keys: missing.join(", "),
        });
    }

    Ok(patched)
}

fn token_ref(secret: &str) -> String {
    format!("${{{{ secrets.{secret} }}}}")
}

fn replace_value(line: &str, key: &str, value: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let indent = &line[..line.len() - trimmed.len()];
    trimmed.strip_prefix(key)?.strip_prefix(':')?;
    Some(format!("{indent}{key}: {value}"))
}
