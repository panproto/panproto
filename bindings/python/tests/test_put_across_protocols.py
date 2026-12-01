"""JSON put through a lens whose source and target schemas name different protocols."""

from __future__ import annotations

import json
from typing import Any

import panproto


def _cross_protocol(name: str, whole: bool) -> panproto.Protocol:
    spec: dict[str, Any] = {
        "name": name,
        "schema_theory": "ThGraph",
        "instance_theory": "ThWType",
        "edge_rules": [],
        "obj_kinds": ["record", "string", "object", "union"],
        "constraint_sorts": [],
    }
    if whole:
        spec["value_kinds"] = {"object": "any"}
    return panproto.define_protocol(spec)


def test_put_json_reads_the_source_back_under_the_source_schemas_protocol() -> None:
    """A lens whose source and target schemas name different protocols.

    The source protocol holds the record ``g`` whole, and its field ``a`` is
    at a union vertex; the target protocol does not, and the lens drops
    ``g``. ``put_json`` reads the source it restores back under the source
    schema's protocol, so the unedited view puts back.
    """
    source_protocol = _cross_protocol("py-cross-source", whole=True)
    target_protocol = _cross_protocol("py-cross-target", whole=False)

    builder = source_protocol.schema()
    builder.vertex("post", "record")
    builder.vertex("post.text", "string")
    builder.edge("post", "post.text", "prop", "text")
    builder.vertex("post.g", "object")
    builder.edge("post", "post.g", "prop", "g")
    builder.vertex("post.g.a", "union")
    builder.edge("post.g", "post.g.a", "prop", "a")
    builder.vertex("post.g.a.x", "string")
    encoded = builder.build().to_dict()
    encoded["variants"] = {
        "post.g.a": [{"id": "post.g.a.x", "parent_vertex": "post.g.a", "tag": "x"}]
    }
    source_schema = panproto.Schema.from_json(json.dumps(encoded))

    builder = target_protocol.schema()
    builder.vertex("post", "record")
    builder.vertex("post.text", "string")
    builder.edge("post", "post.text", "prop", "text")
    target_schema = builder.build()

    migration = panproto.MigrationBuilder()
    migration.map_vertex("post", "post")
    migration.map_vertex("post.text", "post.text")
    lens = panproto.compile_migration(migration.build(), source_schema, target_schema).to_lens()
    record = {"text": "hello", "g": {"a": "kept"}}
    source = panproto.Instance.from_json(source_schema, "post", json.dumps(record))
    view, complement = lens.get(source)
    assert json.loads(view.to_json()) == {"text": "hello"}
    assert json.loads(lens.put_json(view.to_json(), complement)) == record
