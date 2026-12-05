use crate::Error;
use crate::infrastructure::cache::Snapshot;
use ailura_standard::adoption::{Adoption, CodeownersMode};
use ailura_standard::catalog::{ARTIFACTS, CODEOWNERS, Handling, installed};

/// One file this run would produce, before any comparison with the target.
pub struct Rendered {
    pub path: String,
    pub bytes: Vec<u8>,
}

pub fn validate(snapshot: &Snapshot, adoption: &Adoption) -> Result<(), Error> {
    for artifact in ARTIFACTS {
        if installed(artifact, adoption) && !snapshot.exists(artifact.path) {
            return Err(Error::NotFound {
                path: artifact.path.to_string(),
            });
        }
    }
    Ok(())
}

pub fn render(snapshot: &Snapshot, adoption: &Adoption) -> Result<Vec<Rendered>, Error> {
    let mut rendered = Vec::new();
    for artifact in ARTIFACTS {
        if !installed(artifact, adoption) || !snapshot.exists(artifact.path) {
            continue;
        }
        match artifact.handling {
            Handling::Verbatim => copy_verbatim(snapshot, artifact.path, &mut rendered)?,
            Handling::PatchPolicy => {
                let text = snapshot.read(artifact.path)?;
                rendered.push(Rendered {
                    path: artifact.path.to_string(),
                    bytes: super::policy::patch(&text, adoption)?.into_bytes(),
                });
            }
        }
    }

    if let CodeownersMode::Owners(owners) = &adoption.codeowners {
        if !owners.is_empty() {
            rendered.push(Rendered {
                path: CODEOWNERS.to_string(),
                bytes: super::codeowners::render(owners, adoption).into_bytes(),
            });
        }
    }

    rendered.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(rendered)
}

fn copy_verbatim(
    snapshot: &Snapshot,
    artifact: &str,
    rendered: &mut Vec<Rendered>,
) -> Result<(), Error> {
    for relative in snapshot.walk(artifact)? {
        rendered.push(Rendered {
            path: relative.clone(),
            bytes: snapshot.read_bytes(&relative)?,
        });
    }
    Ok(())
}
