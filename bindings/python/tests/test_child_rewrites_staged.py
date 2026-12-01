"""How a lens of two stages puts the fixture views of ``test_child_rewrites``.

Each fixture lens is composed with a lens that changes nothing, on either
side, and ``Lens.compose`` keeps the two as stages. ``put_json`` of the lens
of two stages puts each stage through JSON and checks the source it returns
against the ``get`` of both stages, so it must put back what the fixture
lens puts back and refuse what it refuses.
"""

from __future__ import annotations

import json
from typing import Any

import panproto
import pytest

from .test_child_rewrites import CASES, _lens, _read

pytestmark = pytest.mark.parametrize("case", CASES, ids=lambda case: case["name"])


def _unchanging(schema: panproto.Schema, at: str) -> panproto.Lens:
    document = {"id": "unchanging", "source": "s", "target": "t", "steps": []}
    return panproto.ProtolensChain.from_dsl_json(json.dumps(document), at).instantiate(
        schema, panproto.get_builtin_protocol("atproto")
    )


def _staged(case: dict[str, Any]) -> tuple[panproto.Schema, list[panproto.Lens]]:
    schema, lens = _lens(case)
    unchanging = _unchanging(schema, case["at"])
    staged = [lens.compose(unchanging), unchanging.compose(lens)]
    assert [each.stage_count for each in staged] == [2, 2]
    return schema, staged


def _put_json(lens: panproto.Lens, view: str, complement: panproto.Complement) -> Any:
    try:
        return json.loads(lens.put_json(view, complement))
    except panproto.LensError:
        return "refused"


def test_two_stages_put_an_unedited_view_as_one_does(case: dict[str, Any]) -> None:
    schema, one = _lens(case)
    source = _read(schema, case["source"])
    view, complement = one.get(source)
    expected = _put_json(one, view.to_json(), complement)
    _, staged = _staged(case)
    for lens in staged:
        view, complement = lens.get(source)
        assert json.loads(view.to_json()) == case["view"]
        assert _put_json(lens, view.to_json(), complement) == expected


def test_two_stages_put_as_one_does(case: dict[str, Any]) -> None:
    schema, staged = _staged(case)
    for lens in staged:
        _, complement = lens.get(_read(schema, case["source"]))
        for put in case["puts"]:
            if put["source"] == "refused":
                with pytest.raises(panproto.LensError):
                    lens.put_json(json.dumps(put["view"]), complement)
                continue
            restored = json.loads(lens.put_json(json.dumps(put["view"]), complement))
            assert restored == put["source"], put["view"]
