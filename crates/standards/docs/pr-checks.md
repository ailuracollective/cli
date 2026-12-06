# Verify a pull request revision

Run `ailura standards pr-checks --target-repo OWNER/REPO --pr NUMBER --format json`
with an authenticated GitHub CLI. Remove `--format json` for a human report.
This command reads required status-check rules and legacy branch protection,
then matches check runs and commit statuses against the exact PR head. It
re-reads the revision and required set before reporting success.
An empty or unavailable required set, a moved revision, ambiguous matches,
or an unsupported required workflow is not green. Reading legacy protection
can require additional GitHub permissions; the verifier never changes them.
This check is not a statement that GitHub will permit merge and never merges.
