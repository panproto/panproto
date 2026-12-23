# Schema version control

You will commit a TypeScript interface with the `schema` command, change it, and merge a branch. You need the command from [Install](../how-to/install/index.md#cli).

## Set up and commit

`schema init` creates a repository in `.panproto/`. `schema add` parses the source file into a schema and stages it, and `schema commit` records it.

```sh
mkdir -p vcs-tutorial/src
cd vcs-tutorial
schema init

cat > src/user.ts <<'EOF'
export interface User {
  name: string;
  age: number;
}
EOF

schema add src/user.ts
schema commit -m "v1 user schema"
schema log --oneline
```

The last command prints one line per commit. Your hashes will differ.

```text
faee677 v1 user schema
```

## Commit a change

Rename `age` to `years`, add `email`, and look at the staged diff before committing:

```sh
cat > src/user.ts <<'EOF'
export interface User {
  name: string;
  years: number;
  email: string;
}
EOF

schema add src/user.ts
schema diff --staged
schema commit -m "rename age and add email"
schema log --oneline
```

The diff compares parsed syntax trees, so its report is longer than the two field changes. It contains the new property vertices for `email` and, among many position updates, the line for the rename:

```text
  + vertex src/user.ts::User::$2::$8 (property_signature)
  + vertex src/user.ts::User::$2::$9 (property_identifier)
  ~ constraint src/user.ts::User::$2::$5: literal-value = age -> years
```

## Branch and merge

Add `handle` on a branch, then merge the branch into `main`:

```sh
schema checkout -b feature/handle

cat > src/user.ts <<'EOF'
export interface User {
  name: string;
  years: number;
  email: string;
  handle: string;
}
EOF

schema add src/user.ts
schema commit -m "add handle"
schema checkout main
schema merge feature/handle
schema log --oneline
```

The merge reports success, and the log shows three commits:

```text
Merge successful.
Merged schema has 21 vertices, 20 edges.
104cfce add handle
6817539 rename age and add email
faee677 v1 user schema
```

Since `main` had not moved, the merge was a fast-forward. One difference from [git](https://git-scm.com/) is that `schema checkout` moves the schema history and leaves `src/user.ts` as it is. You edit or generate source files yourself.

## Next

[Put schemas under version control](../how-to/schema-vcs/index.md) covers merges of diverged branches and merge conflicts.
