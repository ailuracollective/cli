# Preflight and publish a draft

Check that the issue is approved before drafting a body. Fill the PR
template from the destination base and use a standalone `Closes #N` line
for the issue. Point the CLI to a trusted local Git checkout of
`ailuracollective/actions` with the revision referenced in the destination's
policy. That revision must include the new preflight entry point; an older
pin is reported as unsupported rather than using another rule version.

```sh
ailura standards pr-draft --target-repo OWNER/REPO --issue 42 \
  --base main --head feat/topic --head-sha FULL_SHA \
  --title 'feat: add the reviewed behavior' --body-file pr.md \
  --actions-dir /path/to/ailuracollective/actions --output json
```

Without `--apply` this command only reads. With `--apply` it creates or
reuses a same-repository draft and verifies its metadata. It does not
push a branch, edit a divergent body, replace conflicting labels, apply
issue approval, request review, or merge. If the label write fails, resolve
access and retry with the same arguments. A mismatched or already-ready
pull request is not reused silently.

The integration requires authenticated `gh`, `git`, Bash, `jq` and
`mktemp`. It currently supports the Ailura policy action in the
destination's `.github/workflows/policy.yml` with literal check inputs and
GitHub issue approval. It does not interpret arbitrary GitHub Actions
workflow expressions or other issue trackers.
