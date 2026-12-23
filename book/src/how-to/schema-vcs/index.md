# Put schemas under version control

Use a panproto repository to commit, branch and merge schemas as structures. You need the [`schema` command](../install/index.md#cli).

## Initialize and commit

```sh
schema init
schema add user.json
schema commit -m "initial user schema"
schema log --oneline
```

`init` creates `.panproto/` with a `main` branch, and may write a `panproto.toml` if it finds source packages. A `.json` path is read as [schema JSON](../define-schema/index.md#write-schema-json); source files are parsed with the [full-AST parsers](../parse-full-ast.md). To add an ATProto Lexicon bundle, point `add` at a directory whose manifest declares an `atproto` package.

Only staged changes are committed. `schema status` shows the branch and head, `schema diff --staged` compares the staged schema with the head commit, and `schema show <commit>` prints one commit.

`schema add --skip-verify` stages without the checks and leaves the stage pending, and `schema commit` refuses a pending stage. `schema commit --skip-verify` accepts it and lists the pending items in the commit's `unverified` field. It also accepts a staged schema whose checks ran and failed, and it does not list that schema. Data that cannot be read as records of the schema is refused with or without the option. In Rust, the option is the field `skip_verify` of [`AddOptions`](https://docs.rs/panproto-vcs/latest/panproto_vcs/repo/struct.AddOptions.html), [`AddDataOptions`](https://docs.rs/panproto-vcs/latest/panproto_vcs/repo/struct.AddDataOptions.html) and [`CommitOptions`](https://docs.rs/panproto-vcs/latest/panproto_vcs/repo/struct.CommitOptions.html).

## Branch and merge

```sh
schema checkout -b feature/add-handle
# add a handle field to user.json
schema add user.json
schema commit -m "add handle"

schema checkout main
schema merge feature/add-handle
```

```text
Merge successful.
Merged schema has 5 vertices, 4 edges.
```

If `main` has not moved, the merge is a fast-forward. If both branches have commits, panproto merges the two schemas against their common ancestor and records a commit with two parents, which `schema log` marks with a `Merge:` line. `--no-commit`, `--squash`, `--no-ff` and `--ff-only` change this. [Version control and merge](../../explanation/vcs-semantics.md#merge-as-a-pushout) describes what a merge computes.

`schema checkout` moves the repository and leaves your source files as they are. `schema log --graph` is accepted and has no effect.

Three limits apply to a merge that is not a fast-forward:

- A vertex that only one branch deleted makes the merge fail.
- The merged schema has no key or reference declarations, so add them again.
- If the two branches rename one field to different names, the merge succeeds without a conflict and keeps both fields.

## Resolve a conflict

Changes that cannot both hold are reported, and the command exits with status 1:

```text
Merge produced 1 conflict(s):
  BothAddedVertexDifferently { vertex_id: "user.handle", ours_kind: "integer", theirs_kind: "string" }
```

No merge commit is made and no editable conflict file is written, so copy the message. Change the schema on one branch so that the two agree, commit it, and merge again:

```sh
schema checkout feature/add-handle
# edit user.json
schema add user.json
schema commit -m "agree on the handle type"
schema checkout main
schema merge feature/add-handle
```

To keep data with these commits, see [Version data with schemas](./data-versioning.md). To mirror history into git, see [Use panproto with git](./git-bridge.md).
