# Version control and merge

panproto keeps schemas in a repository with commits, branches and tags, in the manner of git. It differs from git in what it compares: git merges lines of text, while panproto merges vertices, edges and constraints. Two branches that add different fields to one record thus merge without a conflict even if they edit the same lines of the source file. This page explains how a merge is computed, when it is refused, and what a commit records.

## An example

The first commit on `main` contains the `user` record with `name` and `age`. On one branch we rename `name` to `display_name`. On the other we add a string field `email`. `schema merge` combines them:

```text
Merge successful.
Merged schema has 4 vertices, 3 edges.
```

The four vertices are `user`, `display_name`, `age` and `email`. The merge kept the rename from one side and the addition from the other.

## Three-way merge

A **three-way merge** compares each of the two branches with the last version that they share, called the *base*. For each element there are three cases:

- If one branch changed it, the merge takes that change.
- If both branches made the same change, the merge takes it once.
- If the branches made different changes to the same element, the merge reports a *conflict* and creates no commit.

Suppose that both branches change the kind of `age`, one to a string and the other to a number:

```text
Merge produced 1 conflict(s):
  BothModifiedVertex { vertex_id: "user.age", ours_kind: "string", theirs_kind: "number" }
```

If one branch deletes `age` and the other changes its kind, the conflict is a `DeleteModifyVertex`. The result does not depend on which branch is merged into which, apart from the names *ours* and *theirs*.

Elements are matched by name. If both branches add a string field `email`, the merge keeps one copy and says so:

```text
Both branches added 2 element(s) under the same name; the merge kept one copy of each:
  vertex user.email
  edge user -> user.email email
```

The two elements are the vertex and the edge that attaches it. If the two fields were meant to be different, rename one before you merge.

## Merge as a pushout

Merging schemas resembles combining theories, where a [pushout](./schemas-as-theories.md#composing-theories) glues two theories along a shared part. For schemas, the shared part is the base $B$, and the parts to combine are the two branches $O$ and $T$ [@mimramdigiusto2013categorical]:

$$
\begin{CD}
B @>>> T \\
@VVV @VVV \\
O @>>> M
\end{CD}
$$

Each arrow must be defined on every element of the schema it starts from. A branch that adds a field satisfies this, because everything in the base is still there. A branch that renames one satisfies it as well, because its map sends `name` to `display_name`. A branch that deletes a field does not, because the deleted element has nowhere to go. The account of merge as a pushout thus covers branches that add and rename, and does not cover branches that delete.

Before it commits a merge, panproto checks conditions that the square requires. The maps from $O$ and $T$ into $M$ must be defined on every vertex, every vertex of $M$ must come from one of the branches, and a base element that both branches kept must arrive at the same place in $M$ by both routes. These conditions are necessary for a pushout but do not prove that $M$ is one. The library function `verify_pushout_universal` compares $M$ with one other candidate that you supply, for vertices only. The merge command does not call it.

### Deletions

If one branch deletes `age` and the other adds `email`, the three-way comparison finds no conflict and leaves `age` out of $M$. But the second branch still has `age`, so the map from that branch into $M$ is not defined on it, and the merge is refused:

```text
pushout verification failed: migration from ours is not total: vertex `user.age` is unmapped
```

No commit is created. `schema rebase` and `schema cherry-pick` apply the same check. A change of kind that the search cannot match, such as replacing the integer `age` by a number `years`, counts as a deletion and an addition and is refused as well.

There are two ways to merge a deletion. First, if both branches delete the same field, the merge succeeds, so you can commit the deletion on the other branch before merging. Second, if only one branch has new commits, the merge is a *fast-forward*: it moves the branch to the newer commit without combining anything, and a deletion passes.

### Conflicting renames

If one branch renames `name` to `display_name` and the other renames it to `full_name`, the merge succeeds without a conflict and reports 4 vertices and 3 edges. The result has `display_name`, `full_name` and `age`, because each branch removed `name` and added a new field, and the additions have different names. When both branches have renamed fields, inspect the merged schema, and remove the field you do not want in a new commit.

### Declarations of keys and references

The merged schema does not carry over declarations of keys and references, even those that are unchanged on both branches. Add them again after a merge if your schema uses them.

## Committed data

A commit can include data sets along with the schema. Each data set is stored with the identity of the schema it was written for, so a later commit cannot reinterpret it. A commit records the data sets staged for it, and does not repeat those of the previous commit.

When a merge commit combines two branches that carry data, panproto converts the data of both parents to the merged schema and stores the results, keeping one copy of data sets that turn out to be identical. It also stores the [complements](./lenses-roundtrip.md) of these conversions, so what a conversion dropped can be recovered. As a check, it converts each result back and compares it with the original, which is the GetPut law on that data. If the two differ, there is no commit. Rebase and cherry-pick do the same for the commits they replay.

A migration is recorded in the same way. When you commit a changed schema, panproto derives a migration from the previous version by matching unchanged names and searching for likely renames, and stores it with the commit. A merge derives its maps by the same method, which is how it recognizes that a branch has renamed a field.

## Protocol environments

A repository can define protocols of its own, and the definition of a protocol may change over time. A **protocol environment** is the set of protocol definitions in force at a commit. Data is stored with the definition under which it was written, so changing a protocol does not change the meaning of older data.

A merge combines the environments of the two branches. A protocol edited on one branch takes that edit. If both branches define the same name differently, the merge is refused with a conflict that lists the name.

## What a commit stores

Every object in the repository is stored under the hash of its content, as in git [@merkle1987digital; @chaconstraub2014pro]. Two identical schemas are stored once, and a change to an object gives it a different name. The store recomputes the hash when it reads an object and reports corruption if they differ.

A commit refers to other objects by hash:

- the schema, stored as a tree of files;
- its parent commits, and the migration from the first parent;
- the protocol and the protocol environment;
- the theories used to check it;
- data sets, complements and edit logs, if any.

It also holds the author, the time and the message, and lists any contents that were committed without verification, under `--skip-verify`. [`CommitObject`](https://docs.rs/panproto-vcs/latest/panproto_vcs/object/struct.CommitObject.html) has the complete list of fields.

## What a successful merge establishes

A successful merge establishes that no two edits collided by name and that the conditions above hold. The combined schema may still differ from what either author intended, so review it as you would review merged code.

[Manage schema history](../how-to/schema-vcs/index.md#branch-and-merge) gives the commands, and [Data versioning](../how-to/schema-vcs/data-versioning.md) covers committed data.
