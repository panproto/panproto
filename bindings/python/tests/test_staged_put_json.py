"""The check of the whole lens in ``put_json`` of a lens of two stages.

``put_json`` puts each stage through JSON, from the last, and then checks
the source against the ``get`` of both stages in memory. That ``get`` need
not be the ``get`` of each stage through JSON: where the view of the first
stage holds a field on the record and also on a child, as JSON cannot, the
second stage reads it in memory as it holds it. Each stage may then put its
view while the source has a ``get`` that shows another view, and the check
refuses it.
"""

from __future__ import annotations

import json

import pytest

import panproto

from .test_child_rewrites import CASES, _lens, _read

BY_NAME = {case["name"]: case for case in CASES}
VIEW = {"n": 0, "m": 1}


def test_the_whole_lens_refuses_a_source_each_stage_puts() -> None:
    schema, first = _lens(BY_NAME["null as zero"])
    _, second = _lens(BY_NAME["rewritten, then dropped"])
    both = first.compose(second)
    assert both.stage_count == 2

    source = _read(schema, {"n": 3, "m": 1})
    middle, first_complement = first.get(source)
    _, second_complement = second.get(middle)
    _, complement = both.get(source)

    put_second = second.put_json(json.dumps(VIEW), second_complement)
    stepwise = json.loads(first.put_json(put_second, first_complement))
    assert stepwise == {"n": None, "m": 1}

    # Each stage through JSON shows the view of that source ...
    held = _read(schema, json.loads(first.get(_read(schema, stepwise))[0].to_json()))
    assert json.loads(second.get(held)[0].to_json()) == VIEW
    # ... but the first stage holds n on the record as 0 and on its child as
    # null, and the second, dropping the record's field, shows the child.
    shown, _ = both.get(_read(schema, stepwise))
    assert json.loads(shown.to_json()) == {"n": None, "m": 1}

    with pytest.raises(panproto.LensError, match="/n"):
        both.put_json(json.dumps(VIEW), complement)


def _held_at_every_stage(
    schema: panproto.Schema, stages: list[panproto.Lens], source: panproto.Instance
) -> bool:
    """Whether JSON holds the source and the view of each stage as they are."""
    held = _read(schema, json.loads(source.to_json())).to_dict() == source.to_dict()
    for stage in stages:
        source, complement = stage.get(source)
        read = stage.align_view(_read(schema, json.loads(source.to_json())), complement)
        held = held and read.to_dict() == source.to_dict()
    return held


@pytest.mark.parametrize(
    ("record", "held"),
    [({"n": 0, "m": 1}, True), ({"n": 3, "m": 1}, True), ({"n": None, "m": 1}, False)],
)
def test_the_whole_lens_puts_back_a_source_json_holds_at_every_stage(
    record: dict[str, int | None], held: bool
) -> None:
    schema, first = _lens(BY_NAME["null as zero"])
    _, second = _lens(BY_NAME["rewritten, then dropped"])
    both = first.compose(second)
    source = _read(schema, record)

    assert _held_at_every_stage(schema, [first, second], source) == held
    view, complement = both.get(source)
    if held:
        restored = json.loads(both.put_json(view.to_json(), complement))
        assert restored == json.loads(source.to_json())
    else:
        # The view of the first stage holds n on the record as 0 and on its
        # child as null; JSON holds one n, and put_json refuses the view.
        with pytest.raises(panproto.LensError):
            both.put_json(view.to_json(), complement)
