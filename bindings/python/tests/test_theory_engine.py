"""The theory engine through the Python bindings.

Composition of theory diagrams with provenance and structured refusals,
morphisms with derived-term assignments and equation witnesses, rewriting
checks, and models that carry operation interpretations. Each refusal is
tested by what it rejects and what it reports, not only by what passes.
"""

from __future__ import annotations

import json

import pytest

import panproto
from panproto import (
    CompositionError,
    Constructor,
    Model,
    ModelError,
    MorphismError,
    Theory,
    TheoryBuilder,
    TheoryDiagram,
    TheoryMorphism,
)


def magma(name: str, sort: str = "M", op: str = "mul") -> Theory:
    return TheoryBuilder(name).sort(sort).op(op, [sort, sort], sort, ["a", "b"]).build()


def monoid(name: str = "Monoid") -> Theory:
    return (
        TheoryBuilder(name)
        .sort("M")
        .op("mul", ["M", "M"], "M", ["a", "b"])
        .op("unit", [], "M")
        .eq("assoc", "mul(mul(x, y), z)", "mul(x, mul(y, z))")
        .eq("left_unit", "mul(unit(), x)", "x")
        .eq("right_unit", "mul(x, unit())", "x")
        .build()
    )


def carrier_only(name: str, sort: str = "M") -> Theory:
    return TheoryBuilder(name).sort(sort).build()


def inclusion(name: str, dom: str, cod: str, sorts: dict[str, str]) -> TheoryMorphism:
    return TheoryMorphism(name, dom, cod, sorts)


# ---------------------------------------------------------------------------
# Composition
# ---------------------------------------------------------------------------


def two_magmas_over_a_carrier() -> TheoryDiagram:
    base = carrier_only("Base")
    left = magma("Left", op="mul")
    right = magma("Right", op="add")
    return TheoryDiagram.span(
        ("base", base),
        ("left", left),
        ("right", right),
        inclusion("i1", "Base", "Left", {"M": "M"}),
        inclusion("i2", "Base", "Right", {"M": "M"}),
    )


def test_span_composes_with_provenance_and_inclusions() -> None:
    diagram = two_magmas_over_a_carrier()
    composed = panproto.compose(diagram, result_name="Both")
    theory = composed.theory
    assert theory.name == "Both"
    assert sorted(s["name"] for s in theory.sorts) == ["M"]
    assert sorted(o["name"] for o in theory.ops) == ["add", "mul"]
    provenance = composed.provenance
    assert provenance.members("sort", "M") == [("base", "M"), ("left", "M"), ("right", "M")]
    assert provenance.image("op", "left", "mul") == "mul"
    assert provenance.image("op", "left", "add") is None
    assert {(n, x) for n, x, _ in provenance.entries("op")} == {
        ("left", "mul"),
        ("right", "add"),
    }
    assert composed.report.status == "passed"
    assert composed.report.mode == "explicit_identity"
    assert composed.inclusion("right").op_map == {"add": "add"}
    assert [m.codomain for m in composed.inclusions] == ["Both", "Both", "Both"]
    with pytest.raises(KeyError):
        composed.inclusion("missing")


def test_same_name_symbols_the_diagram_does_not_relate_are_refused() -> None:
    diagram = TheoryDiagram.discrete({"a": magma("A"), "b": magma("B")})
    with pytest.raises(CompositionError) as info:
        panproto.compose(diagram, result_name="R", clash="reject")
    error = info.value
    assert error.kind == "name_clash"
    assert isinstance(error.detail, dict)
    assert error.detail["name"] in {"M", "mul"}
    classes = error.detail["classes"]
    assert isinstance(classes, list)
    nodes = {member["node"] for cls in classes for member in cls}
    assert nodes == {"a", "b"}


def test_amalgamate_identifies_what_explicit_identity_freshens() -> None:
    diagram = TheoryDiagram.discrete({"a": magma("A"), "b": magma("B")})
    merged = panproto.compose(diagram, result_name="R", mode="amalgamate")
    assert merged.theory.sort_count == 1
    assert merged.theory.op_count == 1
    assert merged.report.name_clash_free is False
    fresh = panproto.compose(diagram, result_name="R", clash="freshen")
    assert fresh.theory.sort_count == 2
    assert fresh.theory.op_count == 2
    assert fresh.provenance.image("op", "a", "mul") != fresh.provenance.image("op", "b", "mul")
    assert len(fresh.report.freshened) == 4


def test_a_leg_that_is_not_a_morphism_is_refused_with_its_edge() -> None:
    base = carrier_only("Base")
    diagram = TheoryDiagram(
        {"base": base, "left": magma("Left")},
        [("base", "left", inclusion("bad", "Base", "Left", {"M": "Missing"}))],
    )
    with pytest.raises(CompositionError) as info:
        panproto.compose(diagram, result_name="R")
    assert info.value.kind == "invalid_leg"
    assert isinstance(info.value.detail, dict)
    assert info.value.detail["edge"] == 0


def test_unknown_mode_is_a_value_error() -> None:
    with pytest.raises(ValueError, match="composition mode"):
        panproto.compose(two_magmas_over_a_carrier(), result_name="R", mode="glue")


def test_by_name_span_and_universal_property() -> None:
    base = carrier_only("Base")
    left = magma("Left", op="mul")
    right = magma("Right", op="add")
    diagram = TheoryDiagram.by_name(("base", base), ("left", left), ("right", right))
    composed = panproto.compose(diagram, result_name="Both")
    target = (
        TheoryBuilder("Target")
        .sort("T")
        .op("times", ["T", "T"], "T", ["a", "b"])
        .op("plus", ["T", "T"], "T", ["a", "b"])
        .build()
    )
    legs = [
        TheoryMorphism("b", "Base", "Target", {"M": "T"}),
        TheoryMorphism("l", "Left", "Target", {"M": "T"}, {"mul": "times"}),
        TheoryMorphism("r", "Right", "Target", {"M": "T"}, {"add": "plus"}),
    ]
    mediator, report = composed.verify_universal(diagram, target, legs)
    assert mediator.sort_map == {"M": "T"}
    assert mediator.op_map == {"mul": "times", "add": "plus"}
    # Neither theory has an equation, so the entailment check does not
    # apply, and a check that does not apply establishes nothing.
    assert report.status == "incomplete"
    assert report.records("equation_entailed") == [
        {
            "check": "equation_entailed",
            "subject": "diagram",
            "outcome": {"inapplicable": {"reason": "no_equations"}},
        }
    ]
    broken = [
        legs[0],
        legs[1],
        TheoryMorphism("r", "Right", "Target", {"M": "T"}, {"add": "times"}),
    ]
    with pytest.raises(CompositionError):
        composed.verify_universal(diagram, target, [legs[0]])
    mediator, _ = composed.verify_universal(diagram, target, broken)
    assert mediator.op_map == {"mul": "times", "add": "times"}


def test_derived_term_leg_adds_an_equation() -> None:
    shared = TheoryBuilder("Shared").sort("M").op("twice", ["M"], "M", ["x"]).build()
    diagram = TheoryDiagram.span(
        ("shared", shared),
        ("left", shared),
        ("right", magma("Right")),
        TheoryMorphism.identity(shared),
        TheoryMorphism("double", "Shared", "Right", {"M": "M"}, term_map={"twice": "mul(x, x)"}),
    )
    composed = panproto.compose(diagram, result_name="R")
    added = composed.provenance.added_equations
    assert len(added) == 1
    (edge, node, op) = next(iter(added.values()))
    assert (node, op) == ("shared", "twice")
    assert isinstance(edge, int)


# ---------------------------------------------------------------------------
# Morphisms
# ---------------------------------------------------------------------------


def test_morphism_construction_and_round_trip() -> None:
    m = TheoryMorphism("v", "Monoid", "Ints", {"M": "Z"}, {"unit": "zero"}, {"mul": "add(b, a)"})
    assert m.op_map == {"unit": "zero"}
    assert m.term_map == {"mul": "add(b, a)"}
    assert TheoryMorphism.from_json(m.to_json()) == m
    assert TheoryMorphism.from_dict(m.to_dict()) == m
    with pytest.raises(panproto.GatError, match="both"):
        TheoryMorphism("v", "A", "B", {}, {"f": "g"}, {"f": "g(x)"})
    with pytest.raises(panproto.GatError, match="cannot parse"):
        TheoryMorphism("v", "A", "B", {}, term_map={"f": "g(("})


def test_derived_term_view_is_checked_with_witnesses() -> None:
    # Monoid -> Monoid sending mul(a, b) to mul(b, a) preserves the unit
    # laws syntactically, swapped, but associativity only up to the
    # codomain's theory.
    dom = monoid("Monoid")
    swap = TheoryMorphism(
        "op", "Monoid", "Monoid", {"M": "M"}, {"unit": "unit"}, {"mul": "mul(b, a)"}
    )
    witnesses = panproto.check_morphism_with_witnesses(swap, dom, dom)
    assert len(witnesses) == 3
    by_lhs = {w.lhs: w for w in witnesses}
    left = by_lhs["mul(x, unit())"]
    assert left.kind == "axiom"
    assert left.axiom == "right_unit"
    assert left.is_certified
    assert all(w.premises == [] for w in witnesses if w.kind == "axiom")


def test_a_view_that_breaks_an_equation_is_refused_with_the_equation() -> None:
    dom = monoid("Monoid")
    # Sending unit to mul(...) cannot even typecheck; sending mul to its
    # first argument keeps the signature but breaks left_unit.
    projection = TheoryMorphism(
        "proj", "Monoid", "Monoid", {"M": "M"}, {"unit": "unit"}, {"mul": "a"}
    )
    with pytest.raises(MorphismError) as info:
        panproto.check_morphism(projection, dom, dom)
    assert info.value.kind in {"equation_not_preserved", "equation_preservation_unknown"}
    assert isinstance(info.value.detail, dict)
    assert info.value.detail["equation"] == "left_unit"
    ill_typed = TheoryMorphism(
        "bad", "Monoid", "Monoid", {"M": "M"}, {"unit": "unit"}, {"mul": "nope(a)"}
    )
    with pytest.raises(MorphismError) as info:
        panproto.check_morphism(ill_typed, dom, dom)
    assert info.value.kind == "term_assignment_ill_typed"


PERIOD_LEFT = "s(s(s(f(c()))))"
PERIOD_RIGHT = "s(s(s(s(s(s(s(s(s(f(c()))))))))))"


def shift(name: str = "Shift", *eqs: tuple[str, str, str]) -> Theory:
    # `shift : f(x) = f(s(x))` grows every saturation from an `f`-term
    # without end.
    builder = (
        TheoryBuilder(name)
        .sort("A")
        .op("c", [], "A")
        .op("d", [], "A")
        .op("s", ["A"], "A", ["x"])
        .op("f", ["A"], "A", ["x"])
        .eq("shift", "f(x)", "f(s(x))")
    )
    for eq in eqs:
        builder = builder.eq(*eq)
    return builder.build()


def test_an_equation_is_decided_with_three_answers() -> None:
    assert panproto.EQUATION_DECISION_BUDGET == 512
    dom = monoid()
    assert panproto.decide_equation(dom, "mul(unit(), mul(a, unit()))", "a") == "derivable"
    assert panproto.decide_equation(dom, "mul(a, b)", "mul(b, a)") == "not_derivable"
    three = "f(s(s(s(c()))))"
    assert panproto.decide_equation(shift(), "f(c())", three) == "derivable"
    assert panproto.decide_equation(shift(), "f(c())", three, budget=4) == "derivable"
    assert panproto.decide_equation(shift(), "f(c())", three, budget=3) == "unknown"
    # Refuted by two elements, `c()` and `d()`, with `s` and `f` the identity.
    assert panproto.decide_equation(shift(), "f(c())", "f(d())") == "not_derivable"
    # Not entailed, and true in every model of at most three elements.
    assert panproto.decide_equation(shift(), PERIOD_LEFT, PERIOD_RIGHT) == "unknown"


def test_a_morphism_whose_equation_is_undecided_is_refused() -> None:
    codomain = shift()
    names = {"c": "c", "d": "d", "s": "s", "f": "f"}
    undecided = shift("Period", ("period", PERIOD_LEFT, PERIOD_RIGHT))
    inclusion = TheoryMorphism("m", "Period", "Shift", {"A": "A"}, names)
    with pytest.raises(MorphismError) as info:
        panproto.check_morphism(inclusion, undecided, codomain)
    assert info.value.kind == "equation_preservation_unknown"
    assert info.value.detail["equation"] == "period"
    refuted = shift("CD", ("cd", "f(c())", "f(d())"))
    inclusion = TheoryMorphism("m", "CD", "Shift", {"A": "A"}, names)
    with pytest.raises(MorphismError) as info:
        panproto.check_morphism(inclusion, refuted, codomain)
    assert info.value.kind == "equation_not_preserved"
    derived = shift("Three", ("three", "f(c())", "f(s(s(s(c()))))"))
    m = TheoryMorphism("m", "Three", "Shift", {"A": "A"}, names)
    panproto.check_morphism(m, derived, codomain)
    panproto.check_morphism(m, derived, codomain, budget=4)
    with pytest.raises(MorphismError) as info:
        panproto.check_morphism(m, derived, codomain, budget=3)
    assert info.value.kind == "equation_preservation_unknown"
    assert info.value.detail["equation"] == "three"


def test_morphism_composition_and_application() -> None:
    dom = monoid("Monoid")
    swap = TheoryMorphism(
        "s", "Monoid", "Monoid", {"M": "M"}, {"unit": "unit"}, {"mul": "mul(b, a)"}
    )
    twice = swap.compose(swap, dom)
    assert twice.term_map == {"mul": "mul(a, b)"}
    assert swap.apply_to_term("mul(x, mul(y, z))", dom) == "mul(mul(z, y), x)"
    identity = TheoryMorphism.identity(dom)
    assert identity.op_map == {"mul": "mul", "unit": "unit"}


# ---------------------------------------------------------------------------
# Rewriting
# ---------------------------------------------------------------------------


def rewriting_theory(rules: list[tuple[str, str, str]]) -> Theory:
    builder = (
        TheoryBuilder("Nat")
        .sort("N")
        .op("zero", [], "N")
        .op("succ", ["N"], "N", ["n"])
        .op("add", ["N", "N"], "N", ["a", "b"])
    )
    for name, lhs, rhs in rules:
        builder = builder.directed_eq(name, lhs, rhs, "x")
    return builder.build()


def test_normalization_reaches_normal_forms_and_reports_budget() -> None:
    theory = rewriting_theory(
        [
            ("add_zero", "add(zero(), b)", "b"),
            ("add_succ", "add(succ(a), b)", "succ(add(a, b))"),
        ]
    )
    nf, exhausted = panproto.normalize_term(theory, "add(succ(succ(zero())), succ(zero()))")
    assert nf == "succ(succ(succ(zero())))"
    assert exhausted is False
    _, exhausted = panproto.normalize_term(
        theory, "add(succ(succ(zero())), succ(zero()))", max_steps=1
    )
    assert exhausted is True
    nf, witness = panproto.normalize_with_witness(theory, "add(zero(), zero())")
    assert nf == "zero()"
    assert witness.rhs == "zero()"
    report = panproto.validate_rewrite_system(theory)
    assert report.is_sound
    assert report.warnings == []


def test_rewriting_checks_reject_non_confluent_and_non_terminating_rules() -> None:
    clash = rewriting_theory(
        [
            ("to_zero", "add(a, b)", "zero()"),
            ("to_left", "add(a, b)", "a"),
        ]
    )
    pairs = panproto.check_local_confluence(clash)
    assert any(not p.joins for p in pairs)
    assert not panproto.validate_rewrite_system(clash).is_locally_confluent
    growing = rewriting_theory([("grow", "succ(n)", "succ(succ(n))")])
    violations = panproto.check_termination_via_lpo(growing, ["zero", "succ", "add"])
    assert [v.rule for v in violations] == ["grow"]
    report = panproto.validate_rewrite_system(growing)
    assert not report.is_lpo_terminating
    assert not report.is_sound


# ---------------------------------------------------------------------------
# Models
# ---------------------------------------------------------------------------


def mod3(op: str) -> dict[tuple[int, int], int]:
    if op == "add":
        return {(a, b): (a + b) % 3 for a in range(3) for b in range(3)}
    return {(a, b): (a - b) % 3 for a in range(3) for b in range(3)}


def test_a_model_with_tables_satisfies_the_monoid_laws() -> None:
    model = Model("Monoid", {"M": [0, 1, 2]}, {"mul": mod3("add"), "unit": {(): 0}})
    assert panproto.check_model(model, monoid()) == []
    result = panproto.verify_model(model, monoid())
    assert result.status == "passed"
    assert result.violations == []
    assert result.incomplete is None
    assert model.eval("mul", [2, 2]) == 1
    table = model.table("mul", monoid())
    assert len(table) == 9
    assert dict(table)[(1, 2)] == 0
    assert model.carrier("M") == [0, 1, 2]
    assert model.op_names == ["mul", "unit"]


def test_a_model_violating_laws_is_refuted_with_counterexamples() -> None:
    model = Model("Monoid", {"M": [0, 1, 2]}, {"mul": mod3("sub"), "unit": {(): 0}})
    result = panproto.verify_model(model, monoid())
    assert result.status == "failed"
    refuted = {v.equation for v in result.violations}
    assert refuted == {"assoc", "left_unit"}
    witness = next(v for v in result.violations if v.equation == "left_unit")
    assert witness.lhs_value != witness.rhs_value
    assert set(witness.assignment) == {"x"}


def commutative_addition() -> Theory:
    return (
        TheoryBuilder("C")
        .sort("Z")
        .op("add", ["Z", "Z"], "Z", ["a", "b"])
        .eq("comm", "add(x, y)", "add(y, x)")
        .build()
    )


def test_a_structure_that_is_not_an_algebra_fails_verification() -> None:
    # `add` is constant 7, outside the carrier {0, 1}: `comm` holds of the
    # values, but this is no model, so the equations are not consulted.
    outside = panproto.verify_model(
        Model("C", {"Z": [0, 1]}, {"add": lambda a, b: 7}), commutative_addition()
    )
    assert outside.status == "failed"
    assert outside.violations == []
    assert {(d.kind, d.op, d.sort, tuple(d.args), d.value) for d in outside.interpretation} == {
        ("outside_carrier", "add", "Z", (a, b), 7) for a in (0, 1) for b in (0, 1)
    }
    missing = panproto.verify_model(Model("C", {"Z": [0, 1]}, {}), commutative_addition())
    assert missing.status == "failed"
    assert [(d.kind, d.op) for d in missing.interpretation] == [("missing_operation", "add")]
    raising = panproto.verify_model(
        Model("C", {"Z": [0, 1]}, {"add": lambda a, b: 1 // (a + b)}), commutative_addition()
    )
    assert raising.status == "failed"
    undefined = [d for d in raising.interpretation if d.kind == "undefined"]
    assert [tuple(d.args) for d in undefined] == [(0, 0)]
    assert "ZeroDivisionError" in (undefined[0].error or "")
    no_carrier = panproto.verify_model(
        Model("C", {}, {"add": lambda a, b: 0}), commutative_addition()
    )
    assert [(d.kind, d.sort) for d in no_carrier.interpretation] == [("missing_carrier", "Z")]
    bounded = panproto.verify_model(
        Model("C", {"Z": list(range(4))}, {"add": lambda a, b: (a + b) % 4}),
        commutative_addition(),
        max_assignments=15,
    )
    assert bounded.status == "incomplete"
    assert "add" in (bounded.incomplete or "")


def test_callable_operations_and_constructor_values() -> None:
    model = Model(
        "Monoid",
        {"M": [0, 1, 2]},
        {"mul": lambda a, b: (a + b) % 3, "unit": lambda: 0},
    )
    assert panproto.verify_model(model, monoid()).status == "passed"
    with pytest.raises(ModelError) as info:
        model.eval("missing", [])
    assert info.value.kind == "op_not_found"
    tagged = Constructor("pair", [1, "a", None, [True], {"k": 2}])
    assert tagged.tag == "pair"
    assert tagged.args == [1, "a", None, [True], {"k": 2}]
    assert tagged == Constructor("pair", [1, "a", None, [True], {"k": 2}])
    assert len({tagged, Constructor("pair", [1, "a", None, [True], {"k": 2}])}) == 1
    boxed = Model("Box", {"B": [tagged]}, {"id": {(tagged,): tagged}})
    assert boxed.eval("id", [tagged]) == tagged
    with pytest.raises(TypeError):
        Model("Bad", {"B": [1.5]})


def test_an_incomplete_check_is_not_a_pass() -> None:
    model = Model("Monoid", {"M": list(range(30))}, {"mul": lambda a, b: a, "unit": lambda: 0})
    result = panproto.verify_model(model, monoid(), max_assignments=10)
    assert result.status == "incomplete"
    assert result.incomplete is not None


# ---------------------------------------------------------------------------
# Reducts and their adjoints
# ---------------------------------------------------------------------------


def ints() -> Theory:
    return (
        TheoryBuilder("Ints")
        .sort("Z")
        .op("add", ["Z", "Z"], "Z", ["a", "b"])
        .op("zero", [], "Z")
        .build()
    )


def magma_unit() -> Theory:
    return (
        TheoryBuilder("Monoid")
        .sort("M")
        .op("mul", ["M", "M"], "M", ["a", "b"])
        .op("unit", [], "M")
        .build()
    )


def test_reduct_evaluates_derived_terms_and_migrate_needs_the_domain() -> None:
    f = TheoryMorphism(
        "twice", "Monoid", "Ints", {"M": "Z"}, {"unit": "zero"}, {"mul": "add(b, add(a, a))"}
    )
    z4 = Model("Ints", {"Z": [0, 1, 2, 3]}, {"add": lambda a, b: (a + b) % 4, "zero": {(): 0}})
    reduct = panproto.reduct_model(f, magma_unit(), z4)
    assert reduct.theory_name == "Monoid"
    assert reduct.eval("mul", [3, 1]) == 3
    assert panproto.migrate_model(f, z4, domain=magma_unit()).eval("mul", [1, 1]) == 3
    with pytest.raises(ModelError) as info:
        panproto.migrate_model(f, z4)
    assert info.value.kind == "derived_term_needs_domain"
    assert info.value.detail == {"op": "mul"}


def semilattice() -> Theory:
    return (
        TheoryBuilder("Semilattice")
        .sort("L")
        .op("join", ["L", "L"], "L", ["a", "b"])
        .op("bottom", [], "L")
        .eq("assoc", "join(join(x, y), z)", "join(x, join(y, z))")
        .eq("comm", "join(x, y)", "join(y, x)")
        .eq("idem", "join(x, x)", "x")
        .eq("unit", "join(bottom(), x)", "x")
        .build()
    )


def test_sigma_is_the_free_semilattice_and_infinite_ones_are_refused() -> None:
    sets = carrier_only("Set", "S")
    gens = TheoryMorphism("gens", "Set", "Semilattice", {"S": "L"})
    result = panproto.sigma_model(gens, sets, semilattice(), Model("Set", {"S": [1, 2]}))
    assert len(result.model.carrier("L")) == 4
    images = [image for _, image in result.unit["S"]]
    assert images[0] == Constructor("η[S]", [1])
    joined = result.model.eval("join", images)
    assert joined == result.model.eval("join", list(reversed(images)))
    assert panproto.verify_model(result.model, semilattice()).status == "passed"
    nat = TheoryBuilder("Nat").sort("N").op("succ", ["N"], "N", ["n"]).build()
    to_nat = TheoryMorphism("gens", "Set", "Nat", {"S": "N"})
    with pytest.raises(ModelError) as info:
        panproto.sigma_model(to_nat, sets, nat, Model("Set", {"S": [0]}), max_elements=50)
    assert info.value.kind == "model_budget_exhausted"
    assert isinstance(info.value.detail, dict)
    assert info.value.detail["limit"] == 50


def test_pi_along_an_inclusion_and_its_refusal_of_binary_operations() -> None:
    sets = carrier_only("Set", "S")
    arrow = TheoryBuilder("Arrow").sort("U").sort("V").op("h", ["U"], "V", ["x"]).build()
    into_target = TheoryMorphism("F", "Set", "Arrow", {"S": "V"})
    pi = panproto.pi_model(into_target, sets, arrow, Model("Set", {"S": [0, 1, 2]}))
    assert len(pi.carrier("U")) == 3
    assert len(pi.carrier("V")) == 3
    family = pi.carrier("U")[0]
    assert isinstance(family, dict)
    assert pi.eval("h", [family]) == {"S|x": family["S|h(x)"]}
    assert [args for args, _ in pi.table("h", arrow)] == [(f,) for f in pi.carrier("U")]
    with pytest.raises(ModelError) as info:
        panproto.pi_model(
            TheoryMorphism("F", "Set", "Semilattice", {"S": "L"}),
            sets,
            semilattice(),
            Model("Set", {"S": [0]}),
        )
    assert info.value.kind == "model_construction_unsupported"


# ---------------------------------------------------------------------------
# Identity and change classification
# ---------------------------------------------------------------------------


def test_content_hash_ignores_labels_and_binder_names_but_not_content() -> None:
    a = (
        TheoryBuilder("A")
        .sort("M")
        .op("mul", ["M", "M"], "M", ["a", "b"])
        .eq("assoc", "mul(mul(x, y), z)", "mul(x, mul(y, z))")
        .build()
    )
    b = (
        TheoryBuilder("B")
        .sort("M")
        .op("mul", ["M", "M"], "M", ["p", "q"])
        .eq("associativity", "mul(u, mul(v, w))", "mul(mul(u, v), w)")
        .build()
    )
    c = (
        TheoryBuilder("A")
        .sort("M")
        .op("mul", ["M", "M"], "M", ["a", "b"])
        .eq("assoc", "mul(mul(x, y), z)", "mul(mul(x, y), z)")
        .build()
    )
    assert panproto.hash_theory_content(a) == panproto.hash_theory_content(b)
    assert panproto.hash_theory(a) != panproto.hash_theory(b)
    assert panproto.hash_theory_content(a) != panproto.hash_theory_content(c)
    assert len(panproto.hash_theory_content(a)) == 64


def test_change_classification_reads_both_inclusions() -> None:
    old = magma("Old")
    added = (
        TheoryBuilder("New")
        .sort("M")
        .op("mul", ["M", "M"], "M", ["a", "b"])
        .op("unit", [], "M")
        .build()
    )
    report = panproto.classify_theory_change(old, added)
    assert report.classification == "backward-compatible"
    assert (report.clients, report.models) == ("passed", "failed")
    assert report.changes == [
        {"kind": "added_op", "name": "unit", "breaks_clients": False, "breaks_models": True}
    ]
    dropped = panproto.classify_theory_change(monoid(), magma_unit())
    assert dropped.classification == "breaking"
    assert dropped.clients == "failed"
    assert {c["kind"] for c in dropped.changes} == {"removed_equation"}
    assert panproto.classify_theory_change(old, magma("Again")).classification == (
        "fully-compatible"
    )


# ---------------------------------------------------------------------------
# Projects
# ---------------------------------------------------------------------------


def two_file_project(builder: panproto.ProjectBuilder) -> panproto.ProjectSchema:
    builder.add_file(
        "src/utils.ts",
        b"export function add(a: number, b: number): number { return a + b; }\n",
    )
    builder.add_file("src/main.ts", b"import { add } from './utils';\nadd(1, 2);\n")
    return panproto.build_project(builder)


def test_projects_resolve_imports_by_the_given_rules() -> None:
    defaults = panproto.default_resolve_rules()
    assert panproto.ProjectBuilder().resolve_rules == defaults
    resolved = two_file_project(panproto.ProjectBuilder()).resolved_imports
    assert resolved
    assert {(r["source_file"], r["target_file"]) for r in resolved} == {
        ("src/main.ts", "src/utils.ts")
    }
    uses = [
        panproto.ResolveRule(
            r.protocol,
            r.import_vertex_kind,
            r.export_vertex_kind,
            r.source_constraint_sort,
            "uses",
        )
        for r in defaults
        if r.protocol == "typescript"
    ]
    project = two_file_project(panproto.ProjectBuilder(resolve_rules=uses))
    kinds = {e.kind for e in project.schema.edges}
    assert "uses" in kinds
    assert "imports" not in kinds
    assert two_file_project(panproto.ProjectBuilder(resolve_rules=[])).resolved_imports == []


# ---------------------------------------------------------------------------
# Protolens chains across theories and schemas
# ---------------------------------------------------------------------------


def graph_protocol() -> panproto.Protocol:
    return panproto.define_protocol(
        {
            "name": "fleet-test",
            "schema_theory": "ThGraph",
            "instance_theory": "ThWType",
            "edge_rules": [],
            "obj_kinds": ["object", "string"],
            "constraint_sorts": [],
        }
    )


def record(proto: panproto.Protocol, *fields: str) -> panproto.Schema:
    builder = proto.schema()
    builder.vertex("r", "object")
    for field in fields:
        builder.vertex(f"r.{field}", "string")
        builder.edge("r", f"r.{field}", "prop", field)
    return builder.build()


def test_chains_apply_across_a_fleet_derive_from_diffs_and_lift() -> None:
    proto = graph_protocol()
    chain = panproto.remove_field("r.title")
    fleet = panproto.apply_to_fleet(
        chain,
        {"has_title": record(proto, "title"), "elsewhere": record(proto)},
        proto,
    )
    assert set(fleet.applied) == {"has_title"}
    assert set(fleet.skipped) == {"elsewhere"}
    assert "r.title" in fleet.skipped["elsewhere"][0]
    derived = panproto.diff_to_protolens(record(proto, "text", "title"), record(proto, "title"))
    assert len(derived) == 2
    assert "drop_schema_edge" in derived.to_json()


def kinded_protocol() -> panproto.Protocol:
    return panproto.define_protocol(
        {
            "name": "kinded-fleet-test",
            "schema_theory": "ThGraph",
            "instance_theory": "ThWType",
            "edge_rules": [],
            "obj_kinds": ["object", "string", "text"],
            "constraint_sorts": [],
        }
    )


def kinded_record(proto: panproto.Protocol, kind: str, *fields: str) -> panproto.Schema:
    builder = proto.schema()
    builder.vertex("r", "object")
    for field in fields:
        builder.vertex(f"r.{field}", kind)
        builder.edge("r", f"r.{field}", "prop", field)
    return builder.build()


def view(lens: panproto.Lens, schema: panproto.Schema, fields: dict[str, str]) -> object:
    record = panproto.Instance.from_json(schema, "r", json.dumps(fields))
    return json.loads(lens.get(record)[0].to_json())


def test_a_chain_lifted_along_a_renaming_reads_the_renamed_schema_alike() -> None:
    proto = kinded_protocol()
    chain = panproto.remove_field("r.title")
    renaming = TheoryMorphism("rename", "Kinds", "Renamed", {"string": "text", "object": "object"})
    lifted = panproto.lift_protolens(chain, renaming)
    original = kinded_record(proto, "string", "title", "body")
    renamed = kinded_record(proto, "text", "title", "body")
    fleet = panproto.apply_to_fleet(
        lifted, {"renamed": renamed, "untitled": kinded_record(proto, "text", "body")}, proto
    )
    assert set(fleet.applied) == {"renamed"}
    assert set(fleet.skipped) == {"untitled"}
    fields = {"title": "t", "body": "b"}
    expected = view(chain.instantiate(original, proto), original, fields)
    assert expected == {"body": "b"}
    assert view(fleet.applied["renamed"], renamed, fields) == expected


def test_a_chain_of_two_steps_applies_across_a_fleet() -> None:
    proto = kinded_protocol()
    doc = {
        "id": "drop_two",
        "source": "s",
        "target": "t",
        "steps": [{"remove_field": "title"}, {"remove_field": "body"}],
    }
    chain = panproto.ProtolensChain.from_dsl_json(json.dumps(doc), "r")
    assert len(chain) == 2
    both = kinded_record(proto, "string", "title", "body", "note")
    fleet = panproto.apply_to_fleet(
        chain, {"both": both, "no_body": kinded_record(proto, "string", "title", "note")}, proto
    )
    assert set(fleet.applied) == {"both"}
    assert set(fleet.skipped) == {"no_body"}
    assert "r.body" in fleet.skipped["no_body"][0]
    fields = {"title": "t", "body": "b", "note": "n"}
    expected = view(chain.instantiate(both, proto), both, fields)
    assert expected == {"note": "n"}
    assert view(fleet.applied["both"], both, fields) == expected


def counter_schema(*fields: str) -> panproto.Schema:
    builder = panproto.get_builtin_protocol("atproto").schema()
    builder.vertex("r:body", "object")
    for field in fields:
        builder.vertex(f"r:body.{field}", "integer")
        builder.edge("r:body", f"r:body.{field}", "prop", field)
    return builder.build()


def test_a_fleet_carries_the_chain_s_value_level_field_transforms() -> None:
    proto = panproto.get_builtin_protocol("atproto")
    doc = {
        "id": "derive",
        "source": "s",
        "target": "t",
        "steps": [{"compute_field": {"target": "derived", "expr": "add count 1"}}],
    }
    chain = panproto.ProtolensChain.from_dsl_json(json.dumps(doc), "r:body")
    schemas = {
        "wide": counter_schema("count", "derived"),
        "narrow": counter_schema("count", "derived", "spare"),
    }
    fleet = panproto.apply_to_fleet(chain, schemas, proto)
    assert set(fleet.applied) == {"wide", "narrow"}
    assert fleet.skipped == {}
    for name, schema in schemas.items():
        record = panproto.Instance.from_json(schema, "r:body", '{"count": 5}')
        direct = chain.instantiate(schema, proto).get(record)[0].to_json()
        through_fleet = fleet.applied[name].get(record)[0].to_json()
        assert json.loads(through_fleet) == json.loads(direct) == {"count": 5, "derived": 6}
