# Version data with schemas

Use data versioning when a commit should record both a schema and the records that conform to it. You need a [repository](./index.md) and a directory of JSON records. In this example `user.json` is a [schema](../define-schema/index.md#write-schema-json) with `name` and `age`, `user-v2.json` renames `age` to `years`, and `records/alice.json` is `{"name":"Alice","age":30}`.

## Commit a schema with its data

```sh
schema add user.json --data records/
schema commit -m "v1 schema and seed data"
```

`--data` stages every `*.json` file directly inside the directory, after checking each against the schema being staged. If any file fails, no data is staged. `--skip-verify` skips the check and leaves the stage pending, which `commit` refuses unless you pass `--skip-verify` there too.

## Evolve the schema

Adding the old records under the new schema fails:

```sh
schema add user-v2.json --data records/
```

```text
Error:   × failed to stage data file records/alice.json; no data files were staged
  ╰─▶ records/alice.json: does not validate against this schema: ["record 0 at
      user: attribute at node 0: attribute age is not declared"]
```

The schema itself stays staged, so do not commit yet, or the commit will record the schema without data. Convert the records with a [migration](../build-migration.md), then add the converted copies:

```sh
schema auto-migrate user.json user-v2.json --monic --json > mapping.json
mkdir records-v2
schema lift --migration mapping.json \
  --src-schema user.json --tgt-schema user-v2.json \
  records/alice.json > records-v2/alice.json

schema add user-v2.json --data records-v2/
schema commit -m "v2 schema and data"
```

`records-v2/alice.json` now holds `name` and `years`. Check the proposed mapping before you use it.

## Check what a commit holds

```sh
schema data status records-v2/
```

```text
Data directory: records-v2/
  1 JSON file(s) found
  HEAD schema: 24a9afb
  1 data set(s) tracked at HEAD
```

This reports what the head commit tracks. It does not read the files or check that they conform.

## Migrate data between commits

`schema data sync records/`, `schema data migrate records/` and `schema checkout <commit> --migrate records/` convert files using a generated lens between two commits' schemas. They share the limits of [Convert data](../convert-data.md): in 0.79.0 a renamed field is not renamed (the command reports success and leaves the file as it was), and a removed field fails with `no morphism found between schemas`. Use `lift` as above for those changes.

To preview a migration between the head and its parent without writing:

```sh
schema data migrate records/ --dry-run --coverage
```

`--range old..new` selects other commits. A successful count does not show that fields were renamed, so inspect the output. `rebase` and `commit --amend` do not migrate any data.
