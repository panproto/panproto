# Your first diff

You will write two versions of a `User` record as [ATProto](https://atproto.com/) [Lexicon](https://atproto.com/specs/lexicon) documents and compare them. You need the `schema` command, which [Install](../how-to/install/index.md#cli) covers.

## Set up

This block creates a directory, the two documents, and a `panproto.toml` manifest. The manifest tells `schema` that the JSON files are ATProto Lexicons; without it the command cannot read them.

```sh
mkdir -p panproto-first-diff
cd panproto-first-diff

cat > panproto.toml <<'EOF'
[workspace]
name = "first-diff"

[[package]]
name = "lexicons"
path = "."
protocol = "atproto"
EOF

cat > user-v1.json <<'EOF'
{
  "lexicon": 1,
  "id": "com.example.user",
  "defs": {
    "main": {
      "type": "record",
      "key": "tid",
      "record": {
        "type": "object",
        "properties": {
          "name": { "type": "string" },
          "age": { "type": "integer" }
        }
      }
    }
  }
}
EOF

cat > user-v2.json <<'EOF'
{
  "lexicon": 1,
  "id": "com.example.user",
  "defs": {
    "main": {
      "type": "record",
      "key": "tid",
      "record": {
        "type": "object",
        "properties": {
          "name": { "type": "string" },
          "years": { "type": "integer" }
        }
      }
    }
  }
}
EOF
```

The two documents differ in one property: `age` in the first is `years` in the second.

## Run the diff

```sh
schema diff user-v1.json user-v2.json
```

```text
4 change(s) detected:

  + vertex com.example.user:body.years (integer)
  - vertex com.example.user:body.age (integer)
  + edge com.example.user:body -> com.example.user:body.years (prop) years
  - edge com.example.user:body -> com.example.user:body.age (prop) age
```

panproto reads each document as a graph of vertices (here the record body and its fields) and labeled edges between them, and it compares the graphs. A [structural diff](../glossary.md#structural-diff) thus reports one field removed and one added.

## Ask for renames

```sh
schema diff user-v1.json user-v2.json --detect-renames
```

The same four changes are printed, followed by a guess:

```text
Detected renames:
  vertex com.example.user:body.age -> com.example.user:body.years (confidence: 0.30)
```

The score ranks candidate pairs. It does not establish that the two fields mean the same thing, so you state that yourself when you write a migration. For a summary alone, `schema diff user-v1.json user-v2.json --stat` prints `2 addition(s), 2 deletion(s)`.

## Next

[Your first schema](./your-first-schema.md) builds the same record in TypeScript and validates data against it.
