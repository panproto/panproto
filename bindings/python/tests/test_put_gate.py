"""Put through the wheel ends with the gate every route of put ends with.

The rows are those of the Rust suite's
``tests/fixtures/child_rewrites/review_seventh.json`` whose complement this
release takes: ``put_json`` of the unedited view gives back the source, and
every view ``put_json`` returns a source for, read back and got again, is the
view it was given; ``put`` of a view aligned from its JSON likewise.
"""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import panproto
import pytest

ROOT = "com.example.note:body"
ROWS: list[dict[str, Any]] = [
    row
    for row in json.loads(
        (
            Path(__file__).parents[3]
            / "tests"
            / "fixtures"
            / "child_rewrites"
            / "review_seventh.json"
        ).read_text()
    )
    if row["taken_by"] == "this release"
]

pytestmark = pytest.mark.parametrize("row", ROWS, ids=lambda row: row["name"])


def _lens(row: dict[str, Any]) -> tuple[panproto.Schema, panproto.Lens]:
    defs: dict[str, Any] = {
        "main": {
            "type": "record",
            "key": "any",
            "record": {"type": "object", "properties": row["properties"]},
        }
    }
    defs.update(row["defs"])
    schema = panproto.parse_schema_bundle(
        "atproto", [{"lexicon": 1, "id": "com.example.note", "defs": defs}]
    )
    document = {
        "id": "rows",
        "source": "s",
        "target": "t",
        "steps": [{"apply_expr": {"field": "n", "expr": "n", "coercion": "projection"}}],
    }
    chain = json.loads(panproto.ProtolensChain.from_dsl_json(json.dumps(document), ROOT).to_json())
    chain["field_transforms"] = row["programs"]
    chain["stages"][0]["field_transforms"] = row["programs"]
    lens = panproto.ProtolensChain.from_json(json.dumps(chain)).instantiate(
        schema, panproto.get_builtin_protocol("atproto")
    )
    return schema, lens


def _read(schema: panproto.Schema, record: Any) -> panproto.Instance:
    return panproto.Instance.from_json(schema, ROOT, json.dumps(record))


def test_the_unedited_view_puts_back_the_source(row: dict[str, Any]) -> None:
    schema, lens = _lens(row)
    view, complement = lens.get(_read(schema, row["source"]))

    assert json.loads(view.to_json()) == row["view"]
    assert json.loads(lens.put_json(json.dumps(row["view"]), complement)) == row["source"]
    assert json.loads(lens.put(view, complement).to_json()) == row["source"]


def test_every_source_put_returns_shows_the_view_it_was_given(row: dict[str, Any]) -> None:
    schema, lens = _lens(row)
    _, complement = lens.get(_read(schema, row["source"]))

    for shown in [row["view"], *row["views"]]:
        try:
            restored = json.loads(lens.put_json(json.dumps(shown), complement))
        except panproto.LensError:
            restored = None
        if restored is not None:
            again, _ = lens.get(_read(schema, restored))
            assert json.loads(again.to_json()) == shown
        try:
            aligned = lens.align_view(_read(schema, shown), complement)
            restored_tree = lens.put(aligned, complement)
        except panproto.LensError:
            continue
        again, _ = lens.get(restored_tree)
        assert json.loads(again.to_json()) == shown
