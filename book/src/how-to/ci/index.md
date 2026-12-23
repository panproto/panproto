# Gate breaking changes in CI

Use this page to fail a build when a pull request breaks a schema. You need the [`schema` CLI](../install/index.md#cli), a git repository, and schema files under `schemas/`. The examples assume ATProto schemas, either Lexicons or [schema JSON](../define-schema/index.md#write-schema-json), with `schemas/user.json` as the one to compare.

`schema compat OLD NEW --protocol atproto` classifies the differences between two versions. It exits 0 if no change is breaking, 1 if one is, and 2 if it cannot run, for instance because a file is missing.

## Gate script

Save this as `scripts/schema-gate.sh` and make it executable. It compares your file with the version at the merge base of your branch and the base branch.

```sh
#!/usr/bin/env bash
# Usage: scripts/schema-gate.sh [BASE_REF]
set -u

base_ref=${1:-origin/main}
schema_file=schemas/user.json
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
base=$tmp/base.json

base_commit=$(git merge-base HEAD "$base_ref") || exit 2
git show "$base_commit:$schema_file" > "$base" || exit 2

schema compat "$base" "$schema_file" --protocol atproto
status=$?

if [ "$status" -eq 1 ] && [ "${BREAKING_CHANGE_ACK:-}" = true ]; then
  echo "warning: breaking change accepted by override" >&2
  exit 0
fi
exit "$status"
```

The override applies only to exit status 1, so a missing or unreadable file still fails the build. Keep the `.json` suffix on the temporary file, because the CLI chooses a parser by extension. Comparing against the tip of the base branch would instead report other people's merged changes as part of yours.

For output that another program reads, add `--format json`. The report has a `classification` field, a `compatible` boolean, and the lists of breaking and non-breaking changes.

If you also keep a migration mapping, check it in a second step. This command reads schema JSON for both sides:

```sh
schema check --src old.json --tgt new.json --mapping migrations/user.json --typecheck
```

## GitHub Actions

This workflow validates every schema JSON file and runs the gate script. A maintainer accepts a breaking change by adding the `breaking-change-acknowledged` label to the pull request.

```yaml
# .github/workflows/panproto.yml
name: panproto

on:
  pull_request:
    types: [opened, synchronize, reopened, labeled, unlabeled]
    paths:
      - 'schemas/**'
      - 'scripts/schema-gate.sh'

jobs:
  schemas:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
        with:
          fetch-depth: 0

      - name: Install schema
        run: cargo install panproto-cli --version 0.79.0 --locked

      - name: Validate
        run: |
          for f in schemas/*.json; do
            schema validate --protocol atproto "$f"
          done

      - name: Breaking-change gate
        env:
          BREAKING_CHANGE_ACK: ${{ contains(github.event.pull_request.labels.*.name, 'breaking-change-acknowledged') }}
        run: scripts/schema-gate.sh "origin/${{ github.base_ref }}"
```

`fetch-depth: 0` fetches the history that `git merge-base` needs. The validation step requires schema JSON, so remove it if `schemas/` holds Lexicons.

## Pre-commit

A pre-commit hook rejects a malformed schema JSON file before it is committed. As a plain git hook, save this as `.git/hooks/pre-commit` and make it executable. It validates the staged content, so unstaged edits do not affect the result.

```sh
#!/usr/bin/env bash
set -euo pipefail

command -v schema >/dev/null || { echo "install the schema CLI" >&2; exit 1; }

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

git diff --cached --name-only --diff-filter=ACM -- 'schemas/*.json' |
while IFS= read -r f; do
  git show ":$f" > "$tmp/staged.json"
  schema validate --protocol atproto "$tmp/staged.json" || { echo "invalid: $f" >&2; exit 1; }
done
```

With the [pre-commit](https://pre-commit.com/) framework, add this to `.pre-commit-config.yaml` and run `pre-commit install`. The loop is needed because pre-commit passes all matching files at once and `schema validate` accepts one.

```yaml
repos:
  - repo: local
    hooks:
      - id: schema-validate
        name: panproto schema validate
        entry: bash -c 'for f in "$@"; do schema validate --protocol atproto "$f" || exit 1; done' --
        language: system
        files: '^schemas/.*\.json$'
```

Contributors can skip local hooks, so keep the CI check as well.
