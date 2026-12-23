# Use panproto with git

Use this guide to keep a panproto repository inside a git project, or to export its state to git.

## Track the repository in git

Keep `.panproto/` next to `.git/`. Each system records its own history:

```sh
git add .panproto/
git commit -m "snapshot panproto state"
```

Objects are named by content hash, so unchanged ones deduplicate. Refs and other mutable files can still conflict in a git merge. A git merge combines files and knows nothing about schemas, so merge schemas with [`schema merge`](./index.md#branch-and-merge), and do not edit files under `.panproto/objects/`.

## Export to a git repository

```sh
schema git export path/to/output-repo --repo .
```

```text
Exported 2 file(s) to path/to/output-repo
Git commit: e94c35c4a3dbabb95d4e2cc47415d1a4f42db258
```

The export writes the current `HEAD` as one git commit holding `commit.json` and `schema.json`. It creates the destination repository if needed, and does not copy earlier history.

`schema git import <repo> HEAD` reads a git repository into memory, prints a count, and exits without changing `.panproto/`. It is useful only to see whether an import succeeds.

## Use a panproto node as a git remote

The `git-remote-panproto` binary, shipped with each release, lets git push to and fetch from a panproto node over XRPC:

```sh
git remote add node panproto://did:plc:abc123/repository-name
```

The address consists of a node's DID and a repository name, so a local path does not work. See [`panproto-git-remote`](https://github.com/panproto/panproto/tree/main/crates/panproto-git-remote) for installation and the other subcommands.
