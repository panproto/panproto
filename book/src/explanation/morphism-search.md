# Finding correspondences

Before you can migrate data, you need to know which old field became which new field. panproto can propose this correspondence: given two schemas, it searches for the best correspondence between them according to a fixed scoring rule, and returns the answer with a score. This page explains what the search considers, what the score means, and how to correct a wrong answer.

## An example

The first version of the `user` record has the fields `name` and `age`, and the second has `display_name` and `age`. The command

```sh
schema auto-migrate user-v1.json user-v2.json
```

prints

```text
Found total morphism (quality: 0.636, bounds: [0.636, 0.636]):

Apex: 3 of 3 vertices (100.0% coverage), 2 edges

Vertex map:
  user -> user
  user.age -> user.age
  user.name -> user.display_name
```

The output says that every vertex of the first schema has a counterpart in the second. It paired `name` with `display_name` because they are the only strings in the two records.

If the second version had dropped `age`, there would be nothing for `user.age` to correspond to, and the search returns a partial answer:

```text
Found span (quality: 0.227, bounds: [0.227, 0.227]):

Apex: 2 of 3 vertices (66.7% coverage), 1 edge
```

## What the search returns

The result of a search is a [span](./migrations-as-morphisms.md#partial-correspondence-as-a-span). Its **apex** is the part of the source schema for which a counterpart was found, and the map sends each element of the apex to that counterpart. *Coverage* is the fraction of source vertices in the apex. A result with full coverage is *total*, which the output calls a total morphism.

The search gives each source vertex either a target vertex or the decision to *drop* it. Some choices are forbidden, and the rest are scored.

### What a correspondence must satisfy

A vertex can only correspond to a vertex of the same kind. In the example, a string can go to a string but not to an integer. If two mapped vertices are joined by an edge that is kept, their counterparts must be joined by an edge of the same kind in the same direction.

The apex must also be a valid schema on its own. If `name` is marked as required, then a `user` without `name` is not a valid part of the source, so the search may keep `user` only if it keeps `name`. This requirement can remove more from the answer than the unmatched field alone. When `name` is optional and the target has only `age`, the apex contains `user` and `age`. When `name` is required, the apex contains the vertex `user.age` alone, because `user` had to be dropped with `name`.

### What the score measures

Among the permitted correspondences, the search returns the one with the highest **quality**, a number between 0 and 1. The quality is a weighted sum of four measures: how similar the names of matched vertices are, what share of the matched edges have equal names, how much the sets of field names on matched records overlap, and how close the numbers of fields on them are. The [alignment reference](../reference/alignment.md#weights) lists the weights.

If two correspondences have the same quality, the one that drops fewer elements wins. The number of dropped elements is reported as coverage and is not subtracted from the quality. A high-quality result can thus still leave part of the source out, and you should read both numbers.

Some facts about a schema do not enter the score:

- Constraints such as a maximum length, default values and similar annotations are not compared. A field may be matched to one with a stricter limit. [`schema check`](./migrations-as-morphisms.md#compatibility) reports the problem afterward.
- Declarations of keys and references are not read. The apex keeps each declaration whose elements all survive.
- Records are never examined. The search sees schemas only.

The weights were chosen by hand and have not been fitted to a collection of known correspondences. The search thus finds the best correspondence under the score, which may differ from the correspondence you intended.

### Comparing two scores

The quality is computed relative to the source schema. You can compare the scores of one source schema against several targets, for instance to find the closest version. Scores of two different source schemas are on different scales, and the scores from A to B and from B to A generally differ.

## Exact and bounded search

The output gives two *bounds* with each quality. The upper bound is a value that no permitted correspondence exceeds, and the lower bound is the quality of the answer. When the two are equal, the answer is proved to be the best one under the score. When they differ, the search stopped early, and a better correspondence may exist somewhere between them.

panproto chooses the search method automatically. It states the search as a *cost function network*, a set of choices with a cost for each combination of neighboring choices [@schiexfargierverfaillie1995valued]. It eliminates the choices one at a time when the tables this creates are small enough [@dechter1999bucket], which always ends with the best answer. This is the usual case for schemas made of records and fields. Otherwise it uses a branch-and-bound method that improves the answer and the bounds as it goes [@allouchedegivrykatsirelosschiexzytnicki2015anytime]. That method stops when it has proved its answer or has used up its limit on steps or operations. The limits are listed under [resource limits](../reference/resource-limits.md), and the Rust library lets you change them and add a time limit.

Three options change the question. With `--total`, a partial answer is an error, and the message says how much was covered:

```text
no total morphism exists: the optimal span covers 2 of 3 source vertices (66.7%)
```

By default two source fields may be sent to the same target field. If the source has `name` and `nickname`, and the target has only `display_name`, both are sent to it, and the command warns you:

```text
warning: the right leg is not injective on vertices, so this migration identifies
two source vertices. Lifting it has no well-defined answer without a rule for
combining them; pass --monic to search for a leg that embeds.
```

With `--monic`, each target vertex is used at most once. In this case the search keeps `nickname` and drops `name`, since fewer characters separate `nickname` from `display_name`.

The library option `iso` also requires that vertices without an edge between them in the source have none in the target [@mccreeshprossertrimble2017partitioning]. Use it to find a part of one schema that occurs unchanged, apart from names, in another.

If the two schemas have nothing in common, the command exits with an error. With `--span`, it reports the empty correspondence and succeeds.

## Evidence and pins

The search can prefer a wrong answer. Suppose that the second version renames `name` to `display_name` and also adds a string field `bio`:

```text
Found total morphism (quality: 0.591, bounds: [0.591, 0.591]):

Vertex map:
  user -> user
  user.age -> user.age
  user.name -> user.bio
```

The bounds are equal, so this is the best answer under the score. Vertex names are compared by the number of characters that must change, divided by the length of the longer name. Going from `user.name` to `user.display_name` changes 8 characters of 17, and going to `user.bio` changes 4 of 9, which is a slightly smaller share.

You correct the correspondence with a **pin**, which fixes the counterpart of a vertex before the search begins. The command `schema lens generate` reads pins from a file:

```json
{
  "anchors": { "user.name": "user.display_name" }
}
```

```sh
schema lens generate --protocol atproto user-v1.json user-v2.json --hints hints.json
```

The search then has to respect the pin, and fills in the rest around it. The quality is 0.589, slightly lower than before, and the resulting lens adds `bio` as a new field. The generated lens does not rename the field itself, as [Convert data](../how-to/convert-data.md) describes. A pin does not override the rule about kinds. If you pin a string to an integer, the only choice left for that vertex is to drop it. Where partial answers are allowed, check the coverage after you add pins.

`schema lens generate` also produces provisional pins of its own. Before searching, it runs a set of matching strategies, which look for equal names, known aliases, shared words and similar descriptions, among other evidence. It searches once with the resulting pins and once without them, and keeps the better result by quality and then by the number of matched vertices. Pins that you supply stay fixed in both searches.

The option `--stringency` decides which strategies run and whether a partial answer is allowed:

| Tier | Evidence used | Partial answers |
|---|---|---|
| `strict` | Equal names and edge labels | No |
| `balanced` (default) | Adds aliases, shared words and descriptions | No |
| `lenient` | Adds types, wrapping and the surrounding structure | Yes |
| `exploratory` | Adds structural guesses and possible type conversions | Yes |

At `balanced`, two schemas for which only a partial correspondence exists give the error `no morphism found between schemas`. Use `lenient` if dropping fields is acceptable. The [alignment reference](../reference/alignment.md#strategies) describes each strategy.

## Reviewing and using a result

Review the vertex map before you use it, pin what is wrong, and run the search again. Once the map is right, save it, since a stored migration does not depend on the score.

The search maps a field to one field. It does not split `name` into `first` and `last`, and does not map a field to one inside a nested record that the source lacks. Write such changes as [lens documents](../how-to/lens-dsl.md).

Coverage describes the source only, so a total correspondence can leave parts of the target unmatched. These parts are the new fields, which need default values if they are required.

[Build a migration](../how-to/build-migration.md#find-a-mapping) gives the commands in order.
