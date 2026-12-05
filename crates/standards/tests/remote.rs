use clap::Parser;
use standards::{Group, Source, VersionsIntent};

#[derive(Parser)]
struct Wrapper {
    #[command(flatten)]
    group: Group,
}

fn parse(args: &[&str]) -> Group {
    let mut argv = vec!["standards".to_string()];
    argv.extend(args.iter().map(|arg| arg.to_string()));
    Wrapper::parse_from(argv).group
}

#[test]
fn the_repository_defaults_to_the_canonical_one() {
    let group = parse(&["list"]);
    assert_eq!(group.repo(), "ailuracollective/standards");
    assert_eq!(group.repo, None, "an unset flag must stay unset");
}

#[test]
fn the_repository_can_be_overridden_before_or_after_the_subcommand() {
    let before = parse(&["--repo", "acme/std", "list"]);
    assert_eq!(before.repo(), "acme/std");

    let after = parse(&["list", "--repo", "acme/std"]);
    assert_eq!(after.repo(), "acme/std");
}

#[test]
fn the_default_version_is_the_latest_release() {
    assert_eq!(parse(&["list"]).source(), Source::LatestRelease);
}

#[test]
fn the_branch_can_be_read_instead() {
    assert_eq!(parse(&["--branch", "list"]).source(), Source::Branch);
}

#[test]
fn an_explicit_reference_can_be_read() {
    assert_eq!(
        parse(&["--rev", "v0.4.0", "list"]).source(),
        Source::Rev("v0.4.0".to_string())
    );
}

#[test]
fn branch_and_explicit_reference_conflict() {
    let err = match Wrapper::try_parse_from(["standards", "--branch", "--rev", "v0.4.0", "list"]) {
        Ok(_) => panic!("--branch and --rev must not be accepted together"),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("cannot be used with"),
        "error: {err}"
    );
}

#[test]
fn versions_can_be_listed_locally_remotely_or_downloaded() {
    assert_eq!(versions_intent(&["versions"]), VersionsIntent::Local);
    assert_eq!(
        versions_intent(&["versions", "--remote"]),
        VersionsIntent::Remote
    );
    assert_eq!(
        versions_intent(&["versions", "--download=2"]),
        VersionsIntent::Download("2".to_string())
    );
}

fn versions_intent(args: &[&str]) -> VersionsIntent {
    match parse(args).command {
        standards::Subcommand::Versions(request) => request.intent(),
        other => panic!("expected the versions command, got {other:?}"),
    }
}

#[test]
fn remote_and_download_conflict() {
    let err = match Wrapper::try_parse_from(["standards", "versions", "--remote", "--download=1"]) {
        Ok(_) => panic!("--remote and --download must not be accepted together"),
        Err(err) => err,
    };
    assert!(
        err.to_string().contains("cannot be used with"),
        "error: {err}"
    );
}

#[test]
fn an_invalid_repository_is_rejected_by_the_client() {
    let err =
        match standards::infrastructure::github::sources::GitHubSource::new("ailuracollective") {
            Ok(_) => panic!("a repository without owner/name must be rejected"),
            Err(err) => err,
        };
    assert!(
        err.to_string().contains("expected owner/name"),
        "error: {err}"
    );
}
