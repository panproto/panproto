"""The lens DSL's ``case`` step through the Python binding.

A ``case`` step runs, at each record, the value-level steps of the first
branch whose predicate holds. These tests compile the same case from a JSON
and from a Nickel document, check that both compile to one case transform,
and put views back through it: the unedited view, an edit within the
selected branch, and an edit of the discriminator that moves the record to
another branch.
"""

from __future__ import annotations

import json
from typing import Any

import pytest

import panproto

ROOT = "com.example.note:body"

CASE_JSON = json.dumps(
    {
        "id": "ratings",
        "source": "s",
        "target": "t",
        "steps": [
            {
                "case": {
                    "branches": [
                        {
                            "when": 'kind == "review"',
                            "then": [
                                {
                                    "apply_expr": {
                                        "field": "rating",
                                        "expr": "rating + 1",
                                        "inverse": "rating - 1",
                                        "coercion": "iso",
                                    }
                                }
                            ],
                        },
                        {
                            "when": 'kind == "note"',
                            "then": [
                                {
                                    "apply_expr": {
                                        "field": "rating",
                                        "expr": "rating + 10",
                                        "inverse": "rating - 10",
                                        "coercion": "iso",
                                    }
                                }
                            ],
                        },
                    ]
                }
            }
        ],
    }
)

CASE_NICKEL = """
let L = import "panproto/lens.ncl" in
{
  id = "ratings",
  source = "s",
  target = "t",
  steps = [
    L.case_of
      [
        L.when "kind == \\"review\\"" [L.apply_invertible "rating" "rating + 1" "rating - 1"],
        L.when "kind == \\"note\\"" [L.apply_invertible "rating" "rating + 10" "rating - 10"],
      ]
      [],
  ],
} | L.Lens
"""


def _schema() -> panproto.Schema:
    lexicon = {
        "lexicon": 1,
        "id": "com.example.note",
        "defs": {
            "main": {
                "type": "record",
                "key": "any",
                "record": {
                    "type": "object",
                    "properties": {
                        "kind": {"type": "string"},
                        "rating": {"type": "integer"},
                    },
                },
            }
        },
    }
    return panproto.parse_schema_bundle("atproto", [lexicon])


def _lens(chain: panproto.ProtolensChain) -> tuple[panproto.Schema, panproto.Lens]:
    schema = _schema()
    return schema, chain.instantiate(schema, panproto.get_builtin_protocol("atproto"))


def _read(schema: panproto.Schema, record: dict[str, Any]) -> panproto.Instance:
    return panproto.Instance.from_json(schema, ROOT, json.dumps(record))


CHAINS = {
    "json": lambda: panproto.ProtolensChain.from_dsl_json(CASE_JSON, ROOT),
    "nickel": lambda: panproto.ProtolensChain.from_dsl_nickel(CASE_NICKEL, ROOT),
}


@pytest.fixture(params=sorted(CHAINS))
def chain(request: pytest.FixtureRequest) -> panproto.ProtolensChain:
    return CHAINS[request.param]()


def test_the_case_compiles_to_one_case_transform_at_the_body(
    chain: panproto.ProtolensChain,
) -> None:
    transforms = json.loads(chain.to_json())["field_transforms"]
    assert list(transforms) == [ROOT]
    (case,) = transforms[ROOT]
    branches = case["Case"]["branches"]
    assert [len(branch["transforms"]) for branch in branches] == [1, 1]


def test_get_runs_the_first_branch_whose_predicate_holds(
    chain: panproto.ProtolensChain,
) -> None:
    schema, lens = _lens(chain)
    for kind, rating, shown in [("review", 2, 3), ("note", 2, 12), ("memo", 2, 2)]:
        view, _ = lens.get(_read(schema, {"kind": kind, "rating": rating}))
        assert json.loads(view.to_json()) == {"kind": kind, "rating": shown}


def test_put_inverts_the_branch_the_view_shows(chain: panproto.ProtolensChain) -> None:
    schema, lens = _lens(chain)
    source = {"kind": "review", "rating": 2}
    view, complement = lens.get(_read(schema, source))
    shown = json.loads(view.to_json())

    assert json.loads(lens.put(view, complement).to_json()) == source
    for edited, restored in [
        ({"kind": "review", "rating": 7}, {"kind": "review", "rating": 6}),
        ({"kind": "note", "rating": 15}, {"kind": "note", "rating": 5}),
        ({"kind": "memo", "rating": 4}, {"kind": "memo", "rating": 4}),
    ]:
        assert edited != shown
        put = json.loads(lens.put_json(json.dumps(edited), complement))
        assert put == restored
        again, _ = lens.get(_read(schema, put))
        assert json.loads(again.to_json()) == edited


def test_a_structural_step_in_a_branch_is_refused_at_its_index() -> None:
    document = json.loads(CASE_JSON)
    document["steps"][0]["case"]["branches"][1]["then"].append({"remove_field": "rating"})
    with pytest.raises(panproto.LensError, match="schema-level step `remove_field`"):
        panproto.ProtolensChain.from_dsl_json(json.dumps(document), ROOT)


def _apply_expr_lens(expr: str) -> tuple[panproto.Schema, panproto.Lens]:
    document = {
        "id": "ratings",
        "source": "s",
        "target": "t",
        "steps": [{"apply_expr": {"field": "rating", "expr": expr}}],
    }
    return _lens(panproto.ProtolensChain.from_dsl_json(json.dumps(document), ROOT))


def test_an_expression_level_case_branches_on_the_field_it_rewrites() -> None:
    schema, lens = _apply_expr_lens("case rating > 5 of\n  True -> rating + 1\n  False -> rating")
    for rating, shown in [(7, 8), (2, 2)]:
        view, _ = lens.get(_read(schema, {"kind": "review", "rating": rating}))
        assert json.loads(view.to_json()) == {"kind": "review", "rating": shown}


def test_an_expression_level_case_cannot_read_another_field() -> None:
    schema, lens = _apply_expr_lens(
        'case kind == "review" of\n  True -> rating + 1\n  False -> rating'
    )
    with pytest.raises(panproto.LensError, match="unbound variable: kind"):
        lens.get(_read(schema, {"kind": "review", "rating": 2}))
