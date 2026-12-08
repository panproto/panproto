"""GetPut through ``put_json``, statement 1 of L-lenses-5 in the book.

Where JSON holds a source and its view as they are (each, written as JSON
and read back as ``put_json`` reads it, is itself again), ``put_json`` of
the unedited view returns the source. The views below are ones JSON does
not hold, which the statement names.
"""

from __future__ import annotations

import json
from typing import TYPE_CHECKING, Any

import pytest

from .test_child_rewrites import CASES, ROOT, _lens, _read

if TYPE_CHECKING:
    import panproto

CID = "bafyreidfayvfuwqa7qlnopdjiqrxzs6blmoeu4rujcjtnci5beludirz2a"


def _holds(
    schema: panproto.Schema, lens: panproto.Lens, source: Any
) -> tuple[panproto.Instance, panproto.Instance, panproto.Complement, bool]:
    read = _read(schema, source)
    view, complement = lens.get(read)
    source_held = _read(schema, json.loads(read.to_json())).to_dict() == read.to_dict()
    view_read = _read(schema, json.loads(view.to_json()))
    view_held = lens.align_view(view_read, complement).to_dict() == view.to_dict()
    return read, view, complement, source_held and view_held


@pytest.mark.parametrize("case", CASES, ids=lambda case: case["name"])
def test_put_json_returns_a_source_json_holds_with_its_view(case: dict[str, Any]) -> None:
    schema, lens = _lens(case)
    source, view, complement, held = _holds(schema, lens, case["source"])
    if held:
        restored = json.loads(lens.put_json(view.to_json(), complement))
        assert restored == json.loads(source.to_json())


UNHELD = [
    (
        "an empty record computed into an integer field",
        {"k": {"type": "integer"}, "m": {"type": "unknown"}},
        [{"compute": "k", "to": "m"}],
        {"m": {}},
    ),
    (
        "a record with a $type computed into an integer field",
        {"n": {"type": "integer"}, "m": {"type": "unknown"}},
        [{"compute": "n", "to": "m"}],
        {"m": {"$type": "x", "a": 1}},
    ),
    (
        "a field computed over a blob",
        {"n": {"type": "blob"}, "m": {"type": "integer"}},
        [{"compute": "n", "to": "m + 1", "from": "n - 1"}],
        {
            "n": {"$type": "blob", "ref": {"$link": CID}, "mimeType": "a/b", "size": 3},
            "m": 1,
        },
    ),
    (
        "a blob rewritten",
        {"n": {"type": "blob"}, "m": {"type": "integer"}},
        [{"rewrite": "n", "to": "n"}],
        {
            "n": {"$type": "blob", "ref": {"$link": CID}, "mimeType": "a/b", "size": 3},
            "m": 1,
        },
    ),
]


@pytest.mark.parametrize(("name", "properties", "transforms", "source"), UNHELD)
def test_json_holds_the_source_and_not_the_view(
    name: str, properties: dict[str, Any], transforms: list[dict[str, Any]], source: Any
) -> None:
    case = {"name": name, "at": ROOT, "properties": properties, "transforms": transforms}
    schema, lens = _lens(case)
    read = _read(schema, source)
    assert _read(schema, json.loads(read.to_json())).to_dict() == read.to_dict()
    _, _, _, held = _holds(schema, lens, source)
    assert not held
