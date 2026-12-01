"""How in-memory put treats the fixture views of ``test_child_rewrites``.

In memory, put compares an aligned view as it is held, so it refuses a view
that holds on a child a field ``get`` holds on the record, which
``put_json`` reads. The counts pin how many fixture views in-memory put
agrees on and refuses, so a put that refuses more, or less, fails here.
"""

from __future__ import annotations

import json

import panproto

from .test_child_rewrites import CASES, _lens, _read


def test_in_memory_put_agrees_or_refuses_as_pinned() -> None:
    counts = {"agreed": 0, "refused": 0}
    for case in CASES:
        schema, lens = _lens(case)
        _, complement = lens.get(_read(schema, case["source"]))
        for put in case["puts"]:
            if put["source"] == "refused":
                continue
            aligned = lens.align_view(_read(schema, put["view"]), complement)
            try:
                found = json.loads(lens.put(aligned, complement).to_json())
            except panproto.LensError:
                counts["refused"] += 1
                continue
            assert found == put["source"], (case["name"], put["view"])
            counts["agreed"] += 1
    assert counts == {"agreed": 174, "refused": 46}
