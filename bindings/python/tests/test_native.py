"""Comprehensive tests for the panproto native Python bindings.

Tests every module exposed via panproto._native: schemas, protocols,
migrations, check, instances, I/O, lenses, GAT, expressions, VCS,
and the error hierarchy.
"""

from __future__ import annotations

import json
import re
import subprocess
import sys
import warnings
from typing import TYPE_CHECKING, ClassVar

import pytest

import panproto
import panproto._native

if TYPE_CHECKING:
    from pathlib import Path

    # A stub-only alias: `_native` is a compiled module and exports no such
    # name at run time, which `from __future__ import annotations` above makes
    # harmless.
    from panproto._native import JsonValue


# ---------------------------------------------------------------------------
# Reading a `to_dict()` result
# ---------------------------------------------------------------------------
#
# Everything the bindings hand back as JSON is typed `JsonValue`, a union of
# seven shapes, so `d["k"]["j"]` is only well typed once `d["k"]` has been
# narrowed. These three do the narrowing and assert the shape while they are
# at it, which is stronger than indexing straight through: a field that
# silently changed from a list to an object fails here with the type it found
# rather than further down with an unrelated message.


def obj(value: JsonValue) -> dict[str, JsonValue]:
    """`value` as a JSON object."""
    assert isinstance(value, dict), f"expected an object, got {type(value).__name__}"
    return value


def arr(value: JsonValue) -> list[JsonValue]:
    """`value` as a JSON array."""
    assert isinstance(value, list), f"expected an array, got {type(value).__name__}"
    return value


def text(value: JsonValue) -> str:
    """`value` as a JSON string."""
    assert isinstance(value, str), f"expected a string, got {type(value).__name__}"
    return value


# ---------------------------------------------------------------------------
# Protocol registry
# ---------------------------------------------------------------------------


class TestProtocolRegistry:
    """Tests for the built-in protocol registry."""

    def test_list_builtin_protocols_includes_semantic(self) -> None:
        names = panproto.list_builtin_protocols()
        assert len(names) >= 63
        assert {
            "csv",
            "edgelist-csv",
            "edgelist-tsv",
            "jsonld",
            "ntriples",
            "toml",
            "tsv",
            "turtle",
            "yaml",
        }.issubset(names)
        for canonical in (
            "edi-x12",
            "iso-space",
            "json-schema",
            "k8s-crd",
            "laf-graf",
            "msgpack-schema",
            "rss-atom",
            "swift-mt",
            "vcard-ical",
            "web-annotation",
        ):
            assert canonical in names
            assert canonical.replace("-", "_") not in names

    def test_list_contains_atproto(self) -> None:
        assert "atproto" in panproto.list_builtin_protocols()

    def test_get_builtin_protocol_atproto(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        assert proto.name == "atproto"

    @pytest.mark.parametrize(
        "underscored",
        [
            "edi_x12",
            "iso_space",
            "json_schema",
            "k8s_crd",
            "laf_graf",
            "msgpack_schema",
            "rss_atom",
            "swift_mt",
            "uima_cas",
            "vcard_ical",
            "web_annotation",
        ],
    )
    def test_both_separators_reach_one_protocol(self, underscored: str) -> None:
        hyphenated = underscored.replace("_", "-")
        by_underscore = panproto.get_builtin_protocol(underscored)
        by_hyphen = panproto.get_builtin_protocol(hyphenated)
        assert by_underscore.to_dict() == by_hyphen.to_dict()
        assert by_hyphen.schema_theory != "ThGraph"

    def test_get_builtin_protocol_unknown_raises(self) -> None:
        with pytest.raises(KeyError, match="nonexistent"):
            panproto.get_builtin_protocol("nonexistent")

    def test_protocol_obj_kinds(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        assert "object" in proto.obj_kinds

    def test_protocol_schema_theory(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        assert isinstance(proto.schema_theory, str)
        assert len(proto.schema_theory) > 0

    def test_define_custom_protocol(self) -> None:
        custom = panproto.define_protocol(
            {
                "name": "custom",
                "schema_theory": "ThGraph",
                "instance_theory": "ThWType",
                "edge_rules": [],
                "obj_kinds": ["node"],
                "constraint_sorts": [],
            }
        )
        assert custom.name == "custom"


# ---------------------------------------------------------------------------
# Schema building
# ---------------------------------------------------------------------------


class TestSchemaBuilder:
    """Tests for schema construction via Protocol.schema()."""

    def test_build_minimal_schema(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        schema = b.build()
        assert schema.vertex_count == 1
        assert schema.edge_count == 0

    def test_build_with_edges(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        b.vertex("c", "integer")
        b.edge("t", "c", "prop", "col")
        schema = b.build()
        assert schema.vertex_count == 2
        assert schema.edge_count == 1

    def test_build_with_constraint(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        b.vertex("c", "string")
        b.edge("t", "c", "prop", "id")
        b.constraint("c", "format", "at-uri")
        schema = b.build()
        constraints = schema.constraints_for("c")
        assert len(constraints) == 1
        assert constraints[0].sort == "format"

    def test_build_with_nominal_and_explicit_structural_identity(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("nominal", "object")
        b.vertex("structural", "object")
        b.nominal("nominal", True)
        b.nominal("structural", False)
        schema = b.build()
        assert schema.to_dict()["nominal"] == {
            "nominal": True,
            "structural": False,
        }

    def test_nominal_rejects_missing_vertex(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        with pytest.raises(panproto.SchemaValidationError, match="not found"):
            b.nominal("missing", True)

    def test_duplicate_vertex_raises(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        with pytest.raises(panproto.SchemaValidationError, match="duplicate"):
            b.vertex("t", "object")

    def test_unknown_vertex_kind_raises(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        with pytest.raises(panproto.SchemaValidationError, match="unknown vertex kind"):
            b.vertex("x", "BOGUS_KIND")

    def test_edge_to_missing_vertex_raises(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        with pytest.raises(panproto.SchemaValidationError, match="not found"):
            b.edge("t", "missing", "prop")

    def test_empty_schema_raises(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        with pytest.raises(panproto.SchemaValidationError, match="no vertices"):
            b.build()


# ---------------------------------------------------------------------------
# Schema properties
# ---------------------------------------------------------------------------


class TestSchema:
    """Tests for Schema objects."""

    @pytest.fixture
    def atproto_schema(self) -> panproto.Schema:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("profile", "object")
        b.vertex("profile.handle", "string")
        b.vertex("profile.displayName", "string")
        b.edge("profile", "profile.handle", "prop", "handle")
        b.edge("profile", "profile.displayName", "prop", "displayName")
        b.constraint("profile.handle", "format", "handle")
        return b.build()

    def test_protocol(self, atproto_schema: panproto.Schema) -> None:
        assert atproto_schema.protocol == "atproto"

    def test_vertex_count(self, atproto_schema: panproto.Schema) -> None:
        assert atproto_schema.vertex_count == 3

    def test_edge_count(self, atproto_schema: panproto.Schema) -> None:
        assert atproto_schema.edge_count == 2

    def test_vertices_list(self, atproto_schema: panproto.Schema) -> None:
        ids = {v.id for v in atproto_schema.vertices}
        assert ids == {"profile", "profile.handle", "profile.displayName"}

    def test_vertex_lookup(self, atproto_schema: panproto.Schema) -> None:
        v = atproto_schema.vertex("profile.handle")
        assert v is not None
        assert v.kind == "string"

    def test_vertex_lookup_missing(self, atproto_schema: panproto.Schema) -> None:
        assert atproto_schema.vertex("nonexistent") is None

    def test_has_vertex(self, atproto_schema: panproto.Schema) -> None:
        assert atproto_schema.has_vertex("profile")
        assert not atproto_schema.has_vertex("nonexistent")

    def test_outgoing_edges(self, atproto_schema: panproto.Schema) -> None:
        out = atproto_schema.outgoing_edges("profile")
        assert len(out) == 2

    def test_incoming_edges(self, atproto_schema: panproto.Schema) -> None:
        inc = atproto_schema.incoming_edges("profile.handle")
        assert len(inc) == 1

    def test_normalize(self, atproto_schema: panproto.Schema) -> None:
        normalized = atproto_schema.normalize()
        assert normalized.vertex_count == atproto_schema.vertex_count

    def test_validate(self, atproto_schema: panproto.Schema) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        issues = atproto_schema.validate(proto)
        assert isinstance(issues, list)

    def test_to_json_roundtrip(self, atproto_schema: panproto.Schema) -> None:
        json_str = atproto_schema.to_json()
        restored = panproto.Schema.from_json(json_str)
        assert restored.vertex_count == atproto_schema.vertex_count
        assert restored.edge_count == atproto_schema.edge_count

    def test_to_dict(self, atproto_schema: panproto.Schema) -> None:
        d = atproto_schema.to_dict()
        assert isinstance(d, dict)
        assert "vertices" in d
        assert "protocol" in d

    def test_len(self, atproto_schema: panproto.Schema) -> None:
        assert len(atproto_schema) == 3

    def test_repr(self, atproto_schema: panproto.Schema) -> None:
        r = repr(atproto_schema)
        assert "atproto" in r
        assert "3" in r


# ---------------------------------------------------------------------------
# Diff and classify
# ---------------------------------------------------------------------------


class TestDiffAndClassify:
    """Tests for schema diffing and compatibility classification."""

    @pytest.fixture
    def schemas(self) -> tuple[panproto.Schema, panproto.Schema]:
        proto = panproto.get_builtin_protocol("atproto")
        b1 = proto.schema()
        b1.vertex("t", "object")
        b1.vertex("c", "integer")
        b1.edge("t", "c", "prop", "id")
        s1 = b1.build()

        b2 = proto.schema()
        b2.vertex("t", "object")
        b2.vertex("c", "integer")
        b2.vertex("e", "string")
        b2.edge("t", "c", "prop", "id")
        b2.edge("t", "e", "prop", "email")
        s2 = b2.build()
        return s1, s2

    def test_diff_detects_added_vertex(
        self, schemas: tuple[panproto.Schema, panproto.Schema]
    ) -> None:
        s1, s2 = schemas
        diff = panproto.diff_schemas(s1, s2)
        d = diff.to_dict()
        assert len(arr(d["added_vertices"])) == 1

    def test_classify_compatible(self, schemas: tuple[panproto.Schema, panproto.Schema]) -> None:
        s1, s2 = schemas
        proto = panproto.get_builtin_protocol("atproto")
        diff = panproto.diff_schemas(s1, s2)
        report = diff.classify(proto)
        assert report.compatible is True

    def test_report_text(self, schemas: tuple[panproto.Schema, panproto.Schema]) -> None:
        s1, s2 = schemas
        proto = panproto.get_builtin_protocol("atproto")
        diff = panproto.diff_schemas(s1, s2)
        report = diff.classify(proto)
        text = report.report_text()
        assert "COMPATIBLE" in text

    def test_diff_and_classify_shortcut(
        self, schemas: tuple[panproto.Schema, panproto.Schema]
    ) -> None:
        s1, s2 = schemas
        proto = panproto.get_builtin_protocol("atproto")
        report = panproto.diff_and_classify(s1, s2, proto)
        assert report.compatible is True


# ---------------------------------------------------------------------------
# Morphism and span search
# ---------------------------------------------------------------------------


class TestSpanSearch:
    """`find_span` against `find_best_morphism` on the same schema pairs.

    The pair that motivates the span search is the one where the target
    dropped a field: no total morphism exists, so `find_best_morphism`
    returns `None`, while `find_span` still reports how much of the source
    the target does cover.
    """

    @pytest.fixture
    def protocol(self) -> panproto.Protocol:
        return panproto.get_builtin_protocol("atproto")

    @pytest.fixture
    def wide(self, protocol: panproto.Protocol) -> panproto.Schema:
        b = protocol.schema()
        b.vertex("t", "object")
        b.vertex("t.id", "integer")
        b.vertex("t.email", "string")
        b.edge("t", "t.id", "prop", "id")
        b.edge("t", "t.email", "prop", "email")
        return b.build()

    @pytest.fixture
    def narrow(self, protocol: panproto.Protocol) -> panproto.Schema:
        """`wide` with the string field dropped. Nothing in this schema can
        receive `t.email`, so no total morphism out of `wide` exists."""
        b = protocol.schema()
        b.vertex("t", "object")
        b.vertex("t.id", "integer")
        b.edge("t", "t.id", "prop", "id")
        return b.build()

    def test_no_total_morphism_when_a_field_was_dropped(
        self, wide: panproto.Schema, narrow: panproto.Schema
    ) -> None:
        assert panproto.find_best_morphism(wide, narrow) is None

    def test_span_answers_where_the_morphism_search_refuses(
        self,
        wide: panproto.Schema,
        narrow: panproto.Schema,
        protocol: panproto.Protocol,
    ) -> None:
        span = panproto.find_span(wide, narrow, protocol)
        assert span.is_total is False
        assert "t.email" not in {v.id for v in span.apex.vertices}
        assert span.apex.vertex_count < wide.vertex_count
        assert 0.0 < span.apex_coverage < 1.0

    def test_identity_pair_is_a_total_span(
        self, wide: panproto.Schema, protocol: panproto.Protocol
    ) -> None:
        span = panproto.find_span(wide, wide, protocol)
        assert span.is_total is True
        assert span.apex_coverage == 1.0
        assert span.apex.vertex_count == wide.vertex_count

    def test_a_total_span_converts_to_the_morphism_shape(
        self, wide: panproto.Schema, protocol: panproto.Protocol
    ) -> None:
        span = panproto.find_span(wide, wide, protocol)
        found = span.as_total_morphism()
        assert found is not None
        assert found.vertex_map["t.email"] == "t.email"

    def test_a_partial_span_has_no_morphism_shape(
        self,
        wide: panproto.Schema,
        narrow: panproto.Schema,
        protocol: panproto.Protocol,
    ) -> None:
        span = panproto.find_span(wide, narrow, protocol)
        assert span.as_total_morphism() is None

    def test_bounds_collapse_exactly_when_optimality_was_proven(
        self,
        wide: panproto.Schema,
        narrow: panproto.Schema,
        protocol: panproto.Protocol,
    ) -> None:
        """The interval is what separates "nothing better exists" from "the
        search ran out of budget", so a proven-optimal answer must report a
        point interval and an unproven one must not claim one."""
        span = panproto.find_span(wide, narrow, protocol)
        lo, hi = span.quality_bounds
        assert lo <= span.quality <= hi
        if span.proven_optimal:
            assert lo == hi

    def test_anchors_are_honoured(
        self,
        wide: panproto.Schema,
        narrow: panproto.Schema,
        protocol: panproto.Protocol,
    ) -> None:
        span = panproto.find_span(wide, narrow, protocol, {"t.id": "t.id"})
        assert obj(span.right.to_dict()["vertex_map"])["t.id"] == "t.id"

    def test_to_dict_carries_the_certificate(
        self,
        wide: panproto.Schema,
        narrow: panproto.Schema,
        protocol: panproto.Protocol,
    ) -> None:
        d = panproto.find_span(wide, narrow, protocol).to_dict()
        for key in (
            "apex",
            "quality",
            "quality_bounds",
            "apex_coverage",
            "proven_optimal",
            "is_total",
            "apex_digest",
        ):
            assert key in d

    def test_overlap_pairs_are_sorted(
        self,
        wide: panproto.Schema,
        narrow: panproto.Schema,
        protocol: panproto.Protocol,
    ) -> None:
        """Sorted so the overlap is a function of the span rather than of a
        hash seed."""
        pairs = panproto.find_span(wide, narrow, protocol).to_overlap()
        # Each entry is a `(source, target)` pair, so the comparison is
        # between lists of lists and the elements have to be narrowed too.
        vertex_pairs = [[text(end) for end in arr(p)] for p in arr(pairs["vertex_pairs"])]
        assert vertex_pairs == sorted(vertex_pairs)

    def test_found_morphism_to_dict_carries_the_edge_map(self, wide: panproto.Schema) -> None:
        """`vertex_map` alone does not determine the morphism: parallel
        edges between the same endpoints are distinguished only by the edge
        map."""
        found = panproto.find_best_morphism(wide, wide)
        assert found is not None
        d = found.to_dict()
        assert "edge_map" in d
        assert len(arr(d["edge_map"])) == wide.edge_count


# ---------------------------------------------------------------------------
# Instance accessors
# ---------------------------------------------------------------------------


class TestInstance:
    """Pins the runtime shape of `Instance` accessors.

    `root`, `node_count`, and `arc_count` are read-only int properties:
    `root` is the root node id, the counts are node/arc tallies.
    `validate(protocol)` returns a `ValidationReport`. These tests fix that
    contract so the type stub and the runtime cannot drift apart unnoticed.
    """

    @pytest.fixture
    def protocol(self) -> panproto.Protocol:
        return panproto.get_builtin_protocol("atproto")

    @pytest.fixture
    def instance(self, protocol: panproto.Protocol) -> panproto.Instance:
        b = protocol.schema()
        b.vertex("post", "record", "app.bsky.feed.post")
        schema = b.build()
        return panproto.Instance.from_json(schema, "post", "{}")

    @staticmethod
    def _bounded(protocol: panproto.Protocol, text: str) -> panproto.Instance:
        """A record whose `text` carries a `maxLength` of 3."""
        b = protocol.schema()
        b.vertex("r", "record", "local.validate.bounded")
        b.vertex("r:body", "object")
        b.vertex("r:body.text", "string")
        b.edge("r", "r:body", "record-schema")
        b.edge("r:body", "r:body.text", "prop", "text")
        b.constraint("r:body.text", "maxLength", "3")
        schema = b.build()
        return panproto.Instance.from_json(schema, "r:body", json.dumps({"text": text}))

    def test_root_is_int_property(self, instance: panproto.Instance) -> None:
        # A property, not a method: accessed without a call it yields an
        # int (the root node id), not a record dict.
        assert isinstance(instance.root, int)

    def test_counts_are_int_properties(self, instance: panproto.Instance) -> None:
        assert isinstance(instance.node_count, int)
        assert isinstance(instance.arc_count, int)
        assert instance.node_count == len(instance)

    def test_validate_returns_a_passing_report(
        self, instance: panproto.Instance, protocol: panproto.Protocol
    ) -> None:
        report = instance.validate(protocol)
        assert isinstance(report, panproto.ValidationReport)
        assert report.status == "passed"
        assert report.passed is True
        assert report.shape == "tree"
        assert report.scope == "instance"
        assert re.fullmatch(r"[0-9a-f]{64}", report.plan)
        assert re.fullmatch(r"[0-9a-f]{64}", report.digest())
        assert report.diagnostics == []
        assert report.incomplete == []
        assert report.messages == []
        # Every compiled check is covered, and on a passing report none
        # failed.
        assert report.coverage
        for check, cov in report.coverage:
            assert isinstance(check["kind"], str)
            instances, passed, failed, incomplete = (
                cov["instances"],
                cov["passed"],
                cov["failed"],
                cov["incomplete"],
            )
            assert isinstance(instances, int)
            assert isinstance(passed, int)
            assert isinstance(failed, int)
            assert isinstance(incomplete, int)
            assert failed == 0
            assert instances == passed + failed + incomplete

    def test_validate_reports_a_broken_constraint(self, protocol: panproto.Protocol) -> None:
        report = self._bounded(protocol, "hello").validate(protocol)
        assert report.status == "failed"
        assert report.passed is False
        [diagnostic] = report.diagnostics
        check = obj(diagnostic["check"])
        assert check["kind"] == "value_constraint"
        assert diagnostic["requirement"] == "required"
        assert diagnostic["violation"] == {
            "value_constraint": {"sort": "maxLength", "bound": "3", "value": {"Str": "hello"}}
        }
        assert report.messages == [
            'value_constraint at node 1: value "hello" breaks maxLength = "3"'
        ]

    def test_validate_passes_within_the_constraint(self, protocol: panproto.Protocol) -> None:
        assert self._bounded(protocol, "hey").validate(protocol).passed

    def test_report_to_dict_is_the_whole_report(
        self, instance: panproto.Instance, protocol: panproto.Protocol
    ) -> None:
        report = instance.validate(protocol)
        d = report.to_dict()
        assert d["status"] == report.status
        assert d["plan"] == report.plan
        assert d["shape"] == report.shape
        assert repr(report) == "ValidationReport(status='passed', diagnostics=0, incomplete=0)"

    def test_validate_requires_a_protocol(self, instance: panproto.Instance) -> None:
        with pytest.raises(TypeError):
            instance.validate()  # pyright: ignore[reportCallIssue]

    def test_to_json_is_str(self, instance: panproto.Instance) -> None:
        assert isinstance(instance.to_json(), str)


# ---------------------------------------------------------------------------
# ProtolensChain
# ---------------------------------------------------------------------------


class TestProtolensChain:
    """Pins `ProtolensChain.instantiate`'s arity.

    `instantiate` takes `(schema, protocol)` and returns a `Lens`. This
    exercises that form so the type stub and the runtime cannot drift
    apart unnoticed."""

    def test_instantiate_takes_schema_and_protocol(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        schema = b.build()
        chain = panproto.ProtolensChain.auto_generate(schema, schema, proto)
        lens = chain.instantiate(schema, proto)
        assert lens is not None

    def test_auto_generate_retains_concrete_field_transforms(self) -> None:
        proto = panproto.define_protocol(
            {
                "name": "auto-transform-test",
                "schema_theory": "ThGraph",
                "instance_theory": "ThWType",
                "edge_rules": [],
                "obj_kinds": ["object", "string"],
                "constraint_sorts": [],
            }
        )
        source_builder = proto.schema()
        source_builder.vertex("r", "object")
        source_builder.vertex("r.text", "string")
        source_builder.edge("r", "r.text", "text", "text")
        source = source_builder.build()

        target_builder = proto.schema()
        target_builder.vertex("r", "object")
        target_builder.vertex("r.text", "string")
        target = target_builder.build()

        chain = panproto.ProtolensChain.auto_generate(source, target, proto, "exploratory")
        encoded = json.loads(chain.to_json())
        assert encoded["field_transforms"] == {"r": [{"DropField": {"key": "text"}}]}

    @staticmethod
    def _value_transform_context() -> tuple[panproto.Protocol, panproto.Schema, panproto.Instance]:
        proto = panproto.get_builtin_protocol("atproto")
        builder = proto.schema()
        builder.vertex("r:body", "object")
        builder.vertex("r:body.count", "integer")
        builder.edge("r:body", "r:body.count", "prop", "count")
        # A value transform writes only an attribute its vertex declares, so
        # the schema declares `derived`, the field the compute step writes.
        builder.vertex("r:body.derived", "integer")
        builder.edge("r:body", "r:body.derived", "prop", "derived")
        schema = builder.build()
        instance = panproto.Instance.from_json(schema, "r:body", '{"count": 5}')
        return proto, schema, instance

    @classmethod
    def _assert_compute_transform(cls, chain: panproto.ProtolensChain) -> None:
        proto, schema, instance = cls._value_transform_context()
        lens = chain.instantiate(schema, proto)
        view, _complement = lens.get(instance)
        assert json.loads(view.to_json())["derived"] == 6

    def test_from_dsl_json_retains_compute_field(self) -> None:
        source = """{
          "id": "test-compute",
          "source": "s",
          "target": "t",
          "steps": [{
            "compute_field": {
              "target": "derived",
              "expr": "add count 1"
            }
          }]
        }"""
        chain = panproto.ProtolensChain.from_dsl_json(source, "r:body")

        encoded = chain.to_json()
        assert "field_transforms" in json.loads(encoded)
        restored = panproto.ProtolensChain.from_json(encoded)
        self._assert_compute_transform(restored)

    @pytest.mark.parametrize(
        "step",
        [
            {"expr": "count + 1", "coercion": "projection"},
            {"expr": "count + 1", "coercion": "opaque"},
            {"expr": "count + 1"},
            {"expr": "count + 1", "inverse": "count - 1", "coercion": "iso"},
        ],
    )
    def test_put_restores_a_rewritten_field(self, step: dict[str, str]) -> None:
        proto, schema, instance = self._value_transform_context()
        document = {
            "id": "rewrite",
            "source": "s",
            "target": "t",
            "steps": [{"apply_expr": {"field": "count", **step}}],
        }
        chain = panproto.ProtolensChain.from_dsl_json(json.dumps(document), "r:body")
        lens = chain.instantiate(schema, proto)

        view, complement = lens.get(instance)
        assert view.to_json() != instance.to_json()
        restored = lens.put(view, complement)

        assert json.loads(restored.to_json()) == json.loads(instance.to_json())
        lens.check_get_put(instance)

    def test_from_dsl_yaml_retains_compute_field(self) -> None:
        source = """
        id: test-compute
        source: s
        target: t
        steps:
          - compute_field:
              target: derived
              expr: add count 1
        """
        chain = panproto.ProtolensChain.from_dsl_yaml(source, "r:body")
        self._assert_compute_transform(chain)

    def test_from_dsl_nickel_retains_compute_field(self) -> None:
        source = """
        let L = import "panproto/lens.ncl" in
        {
          id = "test-compute",
          source = "s",
          target = "t",
          steps = [L.compute "derived" "add count 1"],
        } | L.Lens
        """
        chain = panproto.ProtolensChain.from_dsl_nickel(source, "r:body")
        self._assert_compute_transform(chain)

    def test_from_dsl_path_retains_compute_field(self, tmp_path: Path) -> None:
        source = """{
          "id": "test-compute",
          "source": "s",
          "target": "t",
          "steps": [{
            "compute_field": {
              "target": "derived",
              "expr": "add count 1"
            }
          }]
        }"""
        path = tmp_path / "compute.json"
        path.write_text(source)
        chain = panproto.ProtolensChain.from_dsl_path(path, "r:body")
        self._assert_compute_transform(chain)

    @staticmethod
    def _rename_then_compute_sources() -> tuple[str, str, str]:
        rename = """{
          "id": "rename", "source": "s", "target": "m",
          "steps": [{"rename_field": {"old": "count", "new": "amount"}}]
        }"""
        compute = """{
          "id": "compute", "source": "m", "target": "t",
          "steps": [{"compute_field": {
            "target": "derived", "expr": "add amount 1"
          }}]
        }"""
        mixed = """{
          "id": "mixed", "source": "s", "target": "t",
          "steps": [
            {"rename_field": {"old": "count", "new": "amount"}},
            {"compute_field": {
              "target": "derived", "expr": "add amount 1"
            }}
          ]
        }"""
        return rename, compute, mixed

    @classmethod
    def _assert_rename_then_compute(cls, chain: panproto.ProtolensChain) -> None:
        """The rename is one stage and the compute, which reads the renamed
        field, is the next, so the compute is never moved ahead of the
        rename. No one migration composes the two, so the lens has two
        stages."""
        stages = [obj(stage) for stage in arr(obj(json.loads(chain.to_json()))["stages"])]
        layout = [
            (
                [text(obj(step)["name"]) for step in arr(obj(stage["chain"])["steps"])],
                sorted(obj(stage.get("field_transforms", {}))),
            )
            for stage in stages
        ]
        assert layout == [(["rename_edge_count_amount"], []), ([], ["r:body"])]
        proto, schema, instance = cls._value_transform_context()
        lens = chain.instantiate(schema, proto)
        assert lens.stage_count == 2
        view, complement = lens.get(instance)
        shown = obj(json.loads(view.to_json()))
        assert (shown["amount"], shown["derived"]) == (5, 6)
        assert len(arr(complement.to_dict()["stages"])) == 2
        assert lens.put(view, complement).to_json() == instance.to_json()
        restored = json.loads(lens.put_json(view.to_json(), complement))
        assert restored == json.loads(instance.to_json())
        lens.check_laws(instance)
        renamed = cls._rename_then_compute_sources()[0]
        other = panproto.ProtolensChain.from_dsl_json(renamed, "r:body").instantiate(schema, proto)
        with pytest.raises(panproto.LensError, match="path complement has 2 entries"):
            other.put(view, complement)

    def test_mixed_dsl_preserves_transform_order(self) -> None:
        _rename, _compute, mixed = self._rename_then_compute_sources()
        chain = panproto.ProtolensChain.from_dsl_json(mixed, "r:body")
        self._assert_rename_then_compute(chain)

        encoded = chain.to_json()
        assert "stages" in json.loads(encoded)
        self._assert_rename_then_compute(panproto.ProtolensChain.from_json(encoded))

    def test_compose_preserves_transform_order(self) -> None:
        rename, compute, _mixed = self._rename_then_compute_sources()
        first = panproto.ProtolensChain.from_dsl_json(rename, "r:body")
        second = panproto.ProtolensChain.from_dsl_json(compute, "r:body")
        self._assert_rename_then_compute(first.compose(second))

    def test_pipeline_preserves_transform_order(self) -> None:
        rename, compute, _mixed = self._rename_then_compute_sources()
        first = panproto.ProtolensChain.from_dsl_json(rename, "r:body")
        second = panproto.ProtolensChain.from_dsl_json(compute, "r:body")
        self._assert_rename_then_compute(panproto.pipeline([first, second]))

    def test_transform_only_chain_can_be_fused(self) -> None:
        source = """{
          "id": "compute", "source": "s", "target": "t",
          "steps": [{"compute_field": {
            "target": "derived", "expr": "add count 1"
          }}]
        }"""
        chain = panproto.ProtolensChain.from_dsl_json(source, "r:body")
        proto, schema, instance = self._value_transform_context()
        view, _complement = chain.fuse().instantiate(schema, proto).get(instance)
        assert json.loads(view.to_json())["derived"] == 6

    def test_structural_default_survives_ordered_instantiation(self) -> None:
        proto, schema, instance = self._value_transform_context()
        chain = panproto.add_field("r:body", "note", "string")
        view, _complement = chain.instantiate(schema, proto).get(instance)

        assert "note" in json.loads(view.to_json())
        assert json.loads(view.to_json())["note"] is None


# ---------------------------------------------------------------------------
# Migration
# ---------------------------------------------------------------------------


class TestMigration:
    """Tests for migration building, compilation, and application."""

    def test_build_migration(self) -> None:
        mb = panproto.MigrationBuilder()
        mb.map_vertex("a", "b")
        mig = mb.build()
        d = mig.to_dict()
        assert "b" in obj(d["vertex_map"]).values()

    def test_compile_migration(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b1 = proto.schema()
        b1.vertex("t", "object")
        s1 = b1.build()

        b2 = proto.schema()
        b2.vertex("t", "object")
        s2 = b2.build()

        mb = panproto.MigrationBuilder()
        mb.map_vertex("t", "t")
        mig = mb.build()
        compiled = panproto.compile_migration(mig, s1, s2)
        assert compiled is not None

    def test_compose_migrations(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")

        def single(vertex: str) -> panproto.Schema:
            builder = proto.schema()
            builder.vertex(vertex, "object")
            return builder.build()

        def to(src: str, tgt: str) -> panproto.Migration:
            builder = panproto.MigrationBuilder()
            builder.map_vertex(src, tgt)
            return builder.build()

        composed = panproto.compose_migrations(
            to("a", "b"), to("b", "c"), single("a"), single("b"), single("c")
        )
        assert obj(composed.to_dict()["vertex_map"]).get("a") == "c"

        # The first migration drops a vertex that has the name the second
        # gives to a vertex that stays: no one migration does both.
        two = proto.schema()
        two.vertex("a", "object")
        two.vertex("c", "object")
        with pytest.raises(panproto.MigrationError, match="not one migration"):
            panproto.compose_migrations(
                to("a", "b"), to("b", "c"), two.build(), single("b"), single("c")
            )


class TestChains:
    """Chains of several steps, whose get is that of their steps in sequence."""

    ROOT = "com.example.note:body"

    def lexicon(self) -> panproto.Schema:
        fields: dict[str, JsonValue] = {name: {"type": "string"} for name in ("a", "b", "c")}
        record: dict[str, JsonValue] = {"type": "object", "properties": fields}
        main: dict[str, JsonValue] = {"type": "record", "key": "any", "record": record}
        return panproto.parse_schema_bundle(
            "atproto", [{"lexicon": 1, "id": "com.example.note", "defs": {"main": main}}]
        )

    def view(self, chain: panproto.ProtolensChain) -> object:
        schema, proto = self.lexicon(), panproto.get_builtin_protocol("atproto")
        lens = chain.instantiate(schema, proto)
        record = {"a": "A", "b": "B", "c": "C"}
        source = panproto.Instance.from_json(schema, self.ROOT, json.dumps(record))
        view, complement = lens.get(source)
        assert json.loads(lens.put(view, complement).to_json()) == record
        lens.check_laws(source)
        return json.loads(view.to_json())

    def test_two_removals(self) -> None:
        chain = panproto.pipeline(
            [panproto.remove_field(f"{self.ROOT}.a"), panproto.remove_field(f"{self.ROOT}.b")]
        )
        assert self.view(chain) == {"c": "C"}

    def test_a_rename_and_a_removal(self) -> None:
        chain = panproto.pipeline(
            [
                panproto.rename_field(self.ROOT, f"{self.ROOT}.a", "a", "z"),
                panproto.remove_field(f"{self.ROOT}.b"),
            ]
        )
        assert self.view(chain) == {"z": "A", "c": "C"}

    def test_a_document_with_two_steps(self) -> None:
        document = {
            "id": "x",
            "description": "x",
            "source": "a",
            "target": "b",
            "steps": [{"rename_field": {"old": "a", "new": "z"}}, {"remove_field": "b"}],
        }
        chain = panproto.ProtolensChain.from_dsl_json(json.dumps(document), self.ROOT)
        assert self.view(chain) == {"z": "A", "c": "C"}

    def test_a_removed_value_does_not_appear_in_an_added_field(self) -> None:
        chain = panproto.pipeline(
            [
                panproto.remove_field(f"{self.ROOT}.a"),
                panproto.add_field(self.ROOT, "fresh", "string"),
            ]
        )
        view = self.view(chain)
        assert isinstance(view, dict)
        assert "A" not in view.values()


class TestSeveredEdges:
    """A field whose subtree reaches a vertex that another field also uses."""

    BODY = "com.example.note:body"

    def lexicon(self, tags: bool) -> panproto.Schema:
        props: dict[str, JsonValue] = {
            "text": {"type": "string"},
            "author": {"type": "ref", "ref": "#label"},
        }
        if tags:
            props["tags"] = {"type": "array", "items": {"type": "ref", "ref": "#label"}}
        label: dict[str, JsonValue] = {
            "type": "object",
            "required": ["name"],
            "properties": {"name": {"type": "string"}},
        }
        record: dict[str, JsonValue] = {
            "type": "object",
            "required": ["text"],
            "properties": props,
        }
        document: dict[str, JsonValue] = {
            "lexicon": 1,
            "id": "com.example.note",
            "defs": {
                "main": {"type": "record", "key": "any", "record": record},
                "label": label,
            },
        }
        return panproto.parse_schema_bundle("atproto", [document])

    def migration(self, sever: bool) -> panproto.CompiledMigration:
        new, old = self.lexicon(True), self.lexicon(False)

        def key(edge: panproto.Edge) -> dict[str, JsonValue]:
            return {"src": edge.src, "tgt": edge.tgt, "kind": edge.kind, "name": edge.name}

        kept = {vertex.id for vertex in old.vertices}
        old_edges = [key(edge) for edge in old.edges]
        document: dict[str, JsonValue] = {
            "vertex_map": {v.id: v.id for v in new.vertices if v.id in kept},
            "edge_map": [[key(edge), key(edge)] for edge in new.edges if key(edge) in old_edges],
            "hyper_edge_map": {},
            "label_map": [],
            "resolver": [],
            "hyper_resolver": [],
            "expr_resolvers": [],
            "domain": None,
            "codomain": None,
        }
        if sever:
            document["severed"] = [
                key(edge)
                for edge in new.edges
                if (edge.src, edge.tgt) == (self.BODY, f"{self.BODY}.tags")
            ]
        return panproto.compile_migration(panproto.Migration.from_dict(document), new, old)

    RECORDS = (
        {"text": "hi", "author": {"name": "a"}, "tags": []},
        {"text": "hi", "author": {"name": "a"}, "tags": [{"name": "t"}]},
        {"text": "hi", "author": {"name": "a"}, "tags": [{"name": "t"}, {"name": "u"}]},
        {"text": "hi", "tags": [{"name": "t"}]},
    )

    def test_both_routes_project_and_restore_a_populated_field(self) -> None:
        new = self.lexicon(True)
        proto = panproto.get_builtin_protocol("atproto")
        removal = panproto.remove_field(f"{self.BODY}.tags").instantiate(new, proto)
        for lens in (self.migration(sever=True), removal):
            for record in self.RECORDS:
                source = panproto.Instance.from_json(new, self.BODY, json.dumps(record))
                view, complement = lens.get(source)
                expected = {k: v for k, v in record.items() if k != "tags"}
                assert json.loads(view.to_json()) == expected
                restored = lens.put(view, complement)
                assert json.loads(restored.to_json()) == record

    def test_an_omitted_vertex_contracts_and_the_refusal_names_severing(self) -> None:
        new = self.lexicon(True)
        record = json.dumps(self.RECORDS[1])
        source = panproto.Instance.from_json(new, self.BODY, record)
        with pytest.raises(panproto.PanprotoError, match="sever"):
            self.migration(sever=False).get(source)


# ---------------------------------------------------------------------------
# CompiledMigration as a lens
# ---------------------------------------------------------------------------


class TestCompiledMigrationLens:
    """A compiled migration is a lens: it carries a compiled morphism and
    the two schemas it runs between, which is all a lens is. Reaching the
    round-trip laws from it must not require a morphism search, since that
    is the step that does not scale on large schemas."""

    @staticmethod
    def _pair() -> tuple[panproto.Schema, panproto.Schema, panproto.CompiledMigration]:
        proto = panproto.get_builtin_protocol("atproto")

        def build(nsid: str) -> panproto.Schema:
            b = proto.schema()
            b.vertex("r", "record", nsid)
            b.vertex("r:body", "object")
            b.vertex("r:body.text", "string")
            b.edge("r", "r:body", "record-schema")
            b.edge("r:body", "r:body.text", "prop", "text")
            return b.build()

        src = build("local.lenstest.src")
        tgt = build("local.lenstest.tgt")
        mb = panproto.MigrationBuilder()
        for v in ("r", "r:body", "r:body.text"):
            mb.map_vertex(v, v)
        compiled = panproto.compile_migration(mb.build(), src, tgt)
        return src, tgt, compiled

    @staticmethod
    def _instance(src: panproto.Schema) -> panproto.Instance:
        return panproto.Instance.from_json(src, "r:body", '{"text": "hello"}')

    def test_get_returns_a_real_complement(self) -> None:
        src, _tgt, compiled = self._pair()
        _view, complement = compiled.get(self._instance(src))
        # Not a summary dict: the complement itself, which `put` consumes.
        assert isinstance(complement, panproto.Complement)
        assert complement.dropped_node_count == 0
        assert complement.dropped_arc_count == 0

    def test_put_reconstructs_the_source(self) -> None:
        src, _tgt, compiled = self._pair()
        instance = self._instance(src)
        view, complement = compiled.get(instance)
        restored = compiled.put(view, complement)
        # Arcs as well as nodes: a complement that does not carry arc
        # provenance restores the right node set with no edges between
        # them, which serializes to `{}` while the node count still
        # matches. Checking the reconstructed record is what catches that.
        assert restored.node_count == instance.node_count
        assert restored.arc_count == instance.arc_count
        assert json.loads(restored.to_json())["text"] == "hello"

    def test_get_and_put_are_halves_of_the_same_lens(self) -> None:
        """`get`'s complement must be the one `put` consumes. Pairing a
        complement from the lower-level restrict pipeline with the lens
        `put` loses the source's arcs."""
        src, _tgt, compiled = self._pair()
        instance = self._instance(src)
        lens = compiled.to_lens()

        via_migration = compiled.put(*compiled.get(instance))
        via_lens = lens.put(*lens.get(instance))

        assert via_migration.arc_count == via_lens.arc_count == instance.arc_count
        assert via_migration.to_json() == via_lens.to_json() == instance.to_json()

    def test_to_lens_needs_no_morphism_search(self) -> None:
        src, _tgt, compiled = self._pair()
        lens = compiled.to_lens()
        assert isinstance(lens, panproto.Lens)
        # The lens reached this way behaves like any other.
        _view, complement = lens.get(self._instance(src))
        assert isinstance(complement, panproto.Complement)

    @pytest.mark.parametrize("check", ["check_laws", "check_get_put", "check_put_get"])
    def test_round_trip_laws_are_checkable(self, check: str) -> None:
        src, _tgt, compiled = self._pair()
        # Raises on violation; returning None is the pass condition.
        assert getattr(compiled, check)(self._instance(src)) is None

    def test_law_check_matches_the_lens_it_denotes(self) -> None:
        src, _tgt, compiled = self._pair()
        instance = self._instance(src)
        assert compiled.check_laws(instance) is None
        assert compiled.to_lens().check_laws(instance) is None


# ---------------------------------------------------------------------------
# Putting a view back through JSON
# ---------------------------------------------------------------------------


class TestSerializedViewPut:
    """A view that went through JSON puts back the residue its complement
    holds. JSON keeps no node ids, and `Instance.from_json` numbers a view
    afresh, while the complement keys the field a lens dropped by the ids
    `get` gave the view. The lens here drops the nested field `obj.d`, and
    its target schema declares `obj` before `text`, so the reader numbers
    the view differently from `get`."""

    SOURCE: ClassVar[dict[str, JsonValue]] = {"text": "hello", "obj": {"k": "1", "d": "2"}}

    @staticmethod
    def _lens() -> tuple[panproto.Schema, panproto.Schema, panproto.CompiledMigration]:
        proto = panproto.get_builtin_protocol("atproto")

        def build(nsid: str, *, with_d: bool, body_edges: tuple[str, str]) -> panproto.Schema:
            b = proto.schema()
            b.vertex("r", "record", nsid)
            b.vertex("r:body", "object")
            b.vertex("r:body.text", "string")
            b.vertex("r:body.obj", "object")
            b.vertex("r:body.obj.k", "string")
            if with_d:
                b.vertex("r:body.obj.d", "string")
            b.edge("r", "r:body", "record-schema")
            for name in body_edges:
                b.edge("r:body", f"r:body.{name}", "prop", name)
            b.edge("r:body.obj", "r:body.obj.k", "prop", "k")
            if with_d:
                b.edge("r:body.obj", "r:body.obj.d", "prop", "d")
            return b.build()

        src = build("local.nested.src", with_d=True, body_edges=("text", "obj"))
        tgt = build("local.nested.tgt", with_d=False, body_edges=("obj", "text"))
        mb = panproto.MigrationBuilder()
        for v in ("r", "r:body", "r:body.text", "r:body.obj", "r:body.obj.k"):
            mb.map_vertex(v, v)
        return src, tgt, panproto.compile_migration(mb.build(), src, tgt)

    def _get(self, source: dict[str, JsonValue]) -> tuple[panproto.Lens, str, panproto.Complement]:
        src, _tgt, compiled = self._lens()
        lens = compiled.to_lens()
        view, complement = lens.get(panproto.Instance.from_json(src, "r:body", json.dumps(source)))
        return lens, view.to_json(), complement

    def test_an_unedited_view_puts_back_the_nested_dropped_field(self) -> None:
        lens, view_json, complement = self._get(self.SOURCE)
        assert json.loads(view_json) == {"text": "hello", "obj": {"k": "1"}}
        assert json.loads(lens.put_json(view_json, complement)) == self.SOURCE

    def test_an_edited_kept_field_puts_back_both(self) -> None:
        lens, _view_json, complement = self._get(self.SOURCE)
        edited = json.dumps({"text": "bye", "obj": {"k": "9"}})
        assert json.loads(lens.put_json(edited, complement)) == {
            "text": "bye",
            "obj": {"k": "9", "d": "2"},
        }

    def test_an_inserted_sibling_puts_back_both(self) -> None:
        lens, view_json, complement = self._get({"obj": {"k": "1", "d": "2"}})
        assert json.loads(view_json) == {"obj": {"k": "1"}}
        inserted = json.dumps({"text": "new", "obj": {"k": "1"}})
        assert json.loads(lens.put_json(inserted, complement)) == {
            "text": "new",
            "obj": {"k": "1", "d": "2"},
        }

    def test_the_compiled_migration_puts_a_json_view_alike(self) -> None:
        src, _tgt, compiled = self._lens()
        view, complement = compiled.get(
            panproto.Instance.from_json(src, "r:body", json.dumps(self.SOURCE))
        )
        assert json.loads(compiled.put_json(view.to_json(), complement)) == self.SOURCE

    def test_a_view_parsed_by_the_caller_puts_back_once_aligned(self) -> None:
        _src, tgt, _compiled = self._lens()
        lens, view_json, complement = self._get(self.SOURCE)
        parsed = panproto.Instance.from_json(tgt, "r:body", view_json)
        restored = lens.put(lens.align_view(parsed, complement), complement)
        assert json.loads(restored.to_json()) == self.SOURCE

    def test_a_view_rooted_elsewhere_is_refused(self) -> None:
        _src, tgt, _compiled = self._lens()
        lens, _view_json, complement = self._get(self.SOURCE)
        elsewhere = panproto.Instance.from_json(tgt, "r:body.obj", '{"k": "1"}')
        with pytest.raises(panproto.LensError, match="anchored at"):
            lens.align_view(elsewhere, complement)


# ---------------------------------------------------------------------------
# Lift and coverage validate both boundaries
# ---------------------------------------------------------------------------


class TestLiftBoundary:
    """`lift` and `check_coverage` validate the record against the source
    schema under the source protocol, and the result against the target
    schema under the target protocol. A boundary that does not validate is
    a failure that carries its report."""

    @staticmethod
    def _pair(
        tgt_max_length: str | None,
    ) -> tuple[panproto.Protocol, panproto.Schema, panproto.Schema, panproto.CompiledMigration]:
        proto = panproto.get_builtin_protocol("atproto")

        def build(nsid: str, max_length: str | None) -> panproto.Schema:
            b = proto.schema()
            b.vertex("r", "record", nsid)
            b.vertex("r:body", "object")
            b.vertex("r:body.text", "string")
            b.edge("r", "r:body", "record-schema")
            b.edge("r:body", "r:body.text", "prop", "text")
            if max_length is not None:
                b.constraint("r:body.text", "maxLength", max_length)
            return b.build()

        src = build("local.lift.src", None)
        tgt = build("local.lift.tgt", tgt_max_length)
        mb = panproto.MigrationBuilder()
        for v in ("r", "r:body", "r:body.text"):
            mb.map_vertex(v, v)
        return proto, src, tgt, panproto.compile_migration(mb.build(), src, tgt)

    @staticmethod
    def _record(src: panproto.Schema, text: str) -> panproto.Instance:
        return panproto.Instance.from_json(src, "r:body", json.dumps({"text": text}))

    def test_lift_under_one_protocol(self) -> None:
        proto, src, _tgt, compiled = self._pair(None)
        lifted = compiled.lift(self._record(src, "hello"), proto)
        assert json.loads(lifted.to_json())["text"] == "hello"
        assert lifted.validate(proto).passed
        # The target protocol defaults to the source protocol.
        explicit = compiled.lift(self._record(src, "hello"), proto, proto)
        assert explicit.to_json() == lifted.to_json()

    def test_lift_raises_with_the_output_report(self) -> None:
        proto, src, _tgt, compiled = self._pair("3")
        with pytest.raises(panproto.MigrationError) as raised:
            compiled.lift(self._record(src, "hello"), src_protocol=proto, tgt_protocol=proto)
        err = raised.value
        assert err.side == "output"
        assert isinstance(err.report, panproto.ValidationReport)
        assert err.report.status == "failed"
        assert err.report.messages == [
            'value_constraint at node 1: value "hello" breaks maxLength = "3"'
        ]
        assert "breaks maxLength" in str(err)

    def test_other_migration_errors_carry_no_report(self) -> None:
        mb = panproto.MigrationBuilder()
        mb.map_vertex("a", "b")
        mb.map_vertex("c", "b")
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("a", "object")
        b.vertex("c", "object")
        s = b.build()
        with pytest.raises(panproto.MigrationError) as raised:
            panproto.invert_migration(mb.build(), s, s)
        assert raised.value.side is None
        assert raised.value.report is None

    def test_check_coverage_counts_boundary_failures(self) -> None:
        proto, src, tgt, compiled = self._pair("3")
        report = obj(
            panproto.check_coverage(
                compiled,
                [self._record(src, "hey"), self._record(src, "hello")],
                src,
                tgt,
                proto,
            )
        )
        assert report["total_records"] == 2
        assert report["successful"] == 1
        [failure] = arr(report["failed"])
        reason = obj(obj(obj(failure)["reason"])["BoundaryValidation"])
        assert reason["side"] == "output"
        assert obj(reason["report"])["status"] == "failed"

    def test_check_coverage_takes_the_target_protocol(self) -> None:
        proto, src, tgt, compiled = self._pair(None)
        records = [self._record(src, "hello")]
        default = panproto.check_coverage(compiled, records, src, tgt, proto)
        explicit = panproto.check_coverage(
            compiled, records, src, tgt, src_protocol=proto, tgt_protocol=proto
        )
        assert default == explicit
        assert obj(default)["successful"] == 1


# ---------------------------------------------------------------------------
# auto_generate_lens stringency parity
# ---------------------------------------------------------------------------


class TestStringencyParsing:
    """Stringency is accepted case-insensitively and trimmed of
    surrounding whitespace; an empty string is treated as unset for
    parity with the WASM/TypeScript bindings. Unknown tiers raise a
    LensError naming the bad value and the valid tiers."""

    @staticmethod
    def _identity_schemas() -> tuple[panproto.Schema, panproto.Schema]:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        s = b.build()
        return s, s

    @pytest.mark.parametrize("tier", ["strict", "Balanced", "LENIENT", "ExPlOrAtOrY"])
    def test_accepts_every_tier_case_insensitive(self, tier: str) -> None:
        src, tgt = self._identity_schemas()
        proto = panproto.get_builtin_protocol("atproto")
        panproto.auto_generate_lens(src, tgt, proto, stringency=tier)

    @pytest.mark.parametrize("s", ["", "   ", "\t\n"])
    def test_empty_or_whitespace_is_unset(self, s: str) -> None:
        src, tgt = self._identity_schemas()
        proto = panproto.get_builtin_protocol("atproto")
        panproto.auto_generate_lens(src, tgt, proto, stringency=s)

    def test_leading_trailing_whitespace_is_trimmed(self) -> None:
        src, tgt = self._identity_schemas()
        proto = panproto.get_builtin_protocol("atproto")
        panproto.auto_generate_lens(src, tgt, proto, stringency=" Strict ")

    def test_unknown_tier_raises_lens_error_with_message(self) -> None:
        src, tgt = self._identity_schemas()
        proto = panproto.get_builtin_protocol("atproto")
        with pytest.raises(panproto.LensError) as excinfo:
            panproto.auto_generate_lens(src, tgt, proto, stringency="loose")
        msg = str(excinfo.value)
        assert "loose" in msg
        assert "strict" in msg


# ---------------------------------------------------------------------------
# IoRegistry
# ---------------------------------------------------------------------------


class TestIoRegistry:
    """Tests for the I/O protocol registry."""

    def test_create_registry(self) -> None:
        # The wheel's default `format-preserving` feature registers the
        # tree-sitter codecs, including the text, RDF and edge-list ones.
        io = panproto.IoRegistry()
        assert len(io) == 60

    def test_list_protocols(self) -> None:
        io = panproto.IoRegistry()
        protos = io.list_protocols()
        assert "atproto" in protos

    def test_repr(self) -> None:
        io = panproto.IoRegistry()
        assert "60" in repr(io)


class TestAstParserRegistryOverride:
    """Tests for :meth:`AstParserRegistry.override_grammar`."""

    def test_rejects_null_language_ptr(self) -> None:
        reg = panproto.AstParserRegistry()
        with pytest.raises(ValueError, match="language_ptr is null"):
            reg.override_grammar(
                name="qvr",
                extensions=["qvr"],
                language_ptr=0,
                node_types=b"[]",
            )

    def test_rejects_empty_node_types(self) -> None:
        reg = panproto.AstParserRegistry()
        with pytest.raises(ValueError, match="node_types is empty"):
            reg.override_grammar(
                name="qvr",
                extensions=["qvr"],
                language_ptr=0xDEADBEEF,
                node_types=b"",
            )

    def test_companion_tags_query_must_be_utf8(self) -> None:
        """A companion's tags query is checked, not trusted.

        The bytes come from a third-party package, and an unchecked
        conversion would hand tree-sitter's query compiler a ``str``
        whose contents are not UTF-8. The check has to run before the
        language pointer is touched, so the deliberately bogus
        ``language_ptr`` below is never dereferenced: registration is
        refused first, and the constructor turns the refusal into a
        warning naming the grammar.
        """
        import ctypes
        import warnings

        from panproto import _native

        node_types = ctypes.create_string_buffer(b"[]")
        # 0xff and 0xfe cannot begin a valid UTF-8 sequence.
        tags = ctypes.create_string_buffer(b"\xff\xfe(identifier) @name")

        entry = {
            "name": "notutf8grammar",
            "extensions": ["notutf8grammar"],
            "language_ptr": 0xDEADBEEF,
            "node_types_ptr": ctypes.addressof(node_types),
            "node_types_len": 2,
            "tags_query_ptr": ctypes.addressof(tags),
            "tags_query_len": len(tags.raw) - 1,
        }

        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            reg = _native.AstParserRegistry(extra_grammars=[entry])

        messages = [str(w.message) for w in caught]
        assert any("tags_query is not valid UTF-8" in m for m in messages), messages
        assert "notutf8grammar" not in reg.protocol_names()

    def test_rejects_shared_handle(self) -> None:
        # `lens(...)` clones the registry's Arc, blocking override until
        # the lens handle is dropped.
        reg = panproto.AstParserRegistry()
        if not reg.protocol_names():
            pytest.skip("registry has no built-in grammars in this build")
        proto = next(iter(reg.protocol_names()))
        lens = reg.lens(proto)
        with pytest.raises(panproto.PanprotoError, match="shared"):
            reg.override_grammar(
                name=proto,
                extensions=["xyz"],
                language_ptr=0xDEADBEEF,
                node_types=b"[]",
            )
        del lens


# ---------------------------------------------------------------------------
# GIL release around native work
# ---------------------------------------------------------------------------


class TestGilRelease:
    """The long native operations must not hold the interpreter lock."""

    def test_parsing_lets_other_python_threads_run(self) -> None:
        """A parse in flight must not starve the rest of the interpreter.

        The measurement is relative rather than absolute so it says the
        same thing on any machine and in any build profile: count how
        much pure-Python work a spinning thread gets through while a
        parse runs, and compare it against the same interval spent in
        ``time.sleep``, which releases the lock by definition. A parse
        that holds the lock scores a fraction of a percent of the sleep
        baseline; one that releases it scores the same order of
        magnitude.
        """
        import threading
        import time

        reg = panproto.AstParserRegistry()
        if "python" not in reg.protocol_names():
            pytest.skip("this build has no python grammar")

        source = b"".join(
            f"def f_{i}(a, b):\n    return a + b * {i}\n\n".encode() for i in range(200)
        )
        # Warm up: grammar construction and theory extraction happen once.
        reg.parse_with_protocol("python", source, "warm.py")

        # Size the sample so the measurement window is long enough to
        # dwarf thread-scheduling noise in either build profile.
        rounds = 1
        while True:
            start = time.perf_counter()
            for _ in range(rounds):
                reg.parse_with_protocol("python", source, "sample.py")
            window = time.perf_counter() - start
            if window >= 0.2 or rounds >= 512:
                break
            rounds *= 4

        ticks = 0
        stop = threading.Event()

        def spin() -> None:
            nonlocal ticks
            while not stop.is_set():
                ticks += 1

        spinner = threading.Thread(target=spin)
        spinner.start()
        try:
            # Baseline: the lock is demonstrably released for `window`.
            time.sleep(0.05)
            ticks = 0
            start = time.perf_counter()
            time.sleep(window)
            asleep = time.perf_counter() - start
            baseline = ticks

            ticks = 0
            start = time.perf_counter()
            for _ in range(rounds):
                reg.parse_with_protocol("python", source, "measured.py")
            parsing = time.perf_counter() - start
            during = ticks
        finally:
            stop.set()
            spinner.join()

        # Normalize for any drift between the two windows.
        rate_asleep = baseline / asleep
        rate_parsing = during / parsing
        assert rate_parsing > rate_asleep * 0.2, (
            f"python made {rate_parsing:.0f} iterations/s during parsing but "
            f"{rate_asleep:.0f} iterations/s while sleeping: the parse is "
            f"holding the interpreter lock"
        )


# ---------------------------------------------------------------------------
# Expression language
# ---------------------------------------------------------------------------


class TestExpressions:
    """Tests for the expression parser and evaluator."""

    def test_parse_simple_arithmetic(self) -> None:
        expr = panproto.parse_expr("1 + 2")
        assert expr is not None

    def test_eval_simple_arithmetic(self) -> None:
        expr = panproto.parse_expr("1 + 2")
        result = expr.eval()
        assert result == {"Int": 3}

    def test_pretty_roundtrip(self) -> None:
        expr = panproto.parse_expr("1 + 2")
        pp = expr.pretty()
        assert "1" in pp and "2" in pp

    def test_parse_lambda(self) -> None:
        expr = panproto.parse_expr(r"\x -> x")
        pp = expr.pretty()
        assert "x" in pp

    def test_parse_error_raises(self) -> None:
        with pytest.raises(panproto.ExprError):
            panproto.parse_expr("@@@invalid@@@")

    def test_to_dict(self) -> None:
        expr = panproto.parse_expr("42")
        d = expr.to_dict()
        assert isinstance(d, dict)

    def test_repr(self) -> None:
        expr = panproto.parse_expr("1 + 2")
        r = repr(expr)
        assert "Expr(" in r


# ---------------------------------------------------------------------------
# GAT
# ---------------------------------------------------------------------------

# ``Nat`` closed against its two constructors: the smallest theory whose
# closure can be made incoherent one field at a time.
_NAT_OPS: list[JsonValue] = [
    {"name": "zero", "inputs": [], "output": "Nat"},
    {"name": "succ", "inputs": [["n", "Nat", "No"]], "output": "Nat"},
]


def _nat_spec(*, ops: list[JsonValue]) -> dict[str, JsonValue]:
    """Build a theory spec closing ``Nat`` over ``[zero, succ]``."""
    return {
        "name": "NatTheory",
        "extends": [],
        "sorts": [
            {
                "name": "Nat",
                "params": [],
                "kind": "Structural",
                "closure": {"Closed": ["zero", "succ"]},
            }
        ],
        "ops": list(ops),
        "eqs": [],
        "directed_eqs": [],
        "policies": [],
    }


class TestGat:
    """Tests for GAT theory operations."""

    def test_create_theory(self) -> None:
        t = panproto.create_theory(
            {
                "name": "TestTheory",
                "extends": [],
                "sorts": [{"name": "A", "params": [], "kind": "Structural"}],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        assert t.name == "TestTheory"
        assert t.sort_count == 1
        assert t.op_count == 0
        assert t.eq_count == 0

    def test_typecheck_theory_accepts_a_coherent_theory(self) -> None:
        """A closed sort whose constructors are all declared passes."""
        t = panproto.create_theory(_nat_spec(ops=_NAT_OPS))
        assert panproto.typecheck_theory(t) is None

    def test_typecheck_theory_rejects_a_missing_constructor(self) -> None:
        """``create_theory`` alone accepts this; the check is what catches it."""
        t = panproto.create_theory(_nat_spec(ops=[]))
        with pytest.raises(panproto.GatError, match="zero"):
            panproto.typecheck_theory(t)

    def test_typecheck_theory_rejects_a_constructor_outside_the_closure(
        self,
    ) -> None:
        """An op producing a closed sort must be listed in its closure."""
        sneaky: list[JsonValue] = [*_NAT_OPS, {"name": "sneaky", "inputs": [], "output": "Nat"}]
        t = panproto.create_theory(_nat_spec(ops=sneaky))
        with pytest.raises(panproto.GatError, match="sneaky"):
            panproto.typecheck_theory(t)

    def test_typecheck_theory_rejects_a_constructor_of_another_sort(self) -> None:
        """A listed constructor whose output head is a different sort."""
        spec = _nat_spec(ops=_NAT_OPS)
        arr(spec["sorts"]).append({"name": "Other", "params": [], "kind": "Structural"})
        spec["ops"] = [
            {"name": "zero", "inputs": [], "output": "Other"},
            {"name": "succ", "inputs": [["n", "Nat", "No"]], "output": "Nat"},
        ]
        t = panproto.create_theory(spec)
        with pytest.raises(panproto.GatError, match="zero"):
            panproto.typecheck_theory(t)

    def test_theory_sorts_property(self) -> None:
        t = panproto.create_theory(
            {
                "name": "T",
                "extends": [],
                "sorts": [
                    {"name": "X", "params": [], "kind": "Structural"},
                    {"name": "Y", "params": [], "kind": "Structural"},
                ],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        sorts = t.sorts
        assert isinstance(sorts, list)
        assert len(sorts) == 2

    def test_theory_to_dict(self) -> None:
        t = panproto.create_theory(
            {
                "name": "T",
                "extends": [],
                "sorts": [{"name": "A", "params": [], "kind": "Structural"}],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        d = t.to_dict()
        assert d["name"] == "T"

    def test_theory_repr(self) -> None:
        t = panproto.create_theory(
            {
                "name": "Repr",
                "extends": [],
                "sorts": [],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        r = repr(t)
        assert "Repr" in r

    def test_theory_from_json_dsl(self) -> None:
        # JSON surface of panproto-theory-dsl: a `theory` body. This is
        # the round-trip path users hand-author or machine-generate.
        src = json.dumps(
            {
                "id": "dev.panproto.test.simple",
                "description": "Trivial GAT for from_json round-trip.",
                "theory": "ThSimple",
                "sorts": [{"name": "A", "params": []}],
                "ops": [
                    {
                        "name": "id",
                        "inputs": [{"name": "x", "sort": "A"}],
                        "output": "A",
                    },
                ],
                "equations": [],
            }
        )
        t = panproto.Theory.from_json(src)
        assert t.name == "ThSimple"
        assert t.sort_count == 1
        assert t.op_count == 1

    def test_theory_from_json_supports_dependent_sorts(self) -> None:
        # The fixture under crates/panproto-theory-dsl/tests/fixtures/stlc.json
        # is the canonical dependent-sort example. Using the public API
        # exclusively here so we can ship the same expectation in
        # downstream Python projects.
        src = json.dumps(
            {
                "id": "dev.panproto.test.stlc",
                "description": "STLC core (subset).",
                "theory": "STLC",
                "sorts": [
                    {"name": "Ctx", "params": []},
                    {"name": "Ty", "params": []},
                    {
                        "name": "Tm",
                        "params": [
                            {"name": "G", "sort": "Ctx"},
                            {"name": "A", "sort": "Ty"},
                        ],
                    },
                ],
                "ops": [
                    {
                        "name": "arrow",
                        "inputs": [
                            {"name": "A", "sort": "Ty"},
                            {"name": "B", "sort": "Ty"},
                        ],
                        "output": "Ty",
                    },
                    {
                        "name": "lam",
                        "inputs": [
                            {"name": "G", "sort": "Ctx"},
                            {"name": "A", "sort": "Ty"},
                            {"name": "B", "sort": "Ty"},
                            {"name": "body", "sort": "Tm(G, B)"},
                        ],
                        "output": "Tm(G, arrow(A, B))",
                    },
                ],
                "equations": [],
            }
        )
        t = panproto.Theory.from_json(src)
        assert t.name == "STLC"
        assert t.sort_count == 3
        # `lam`'s output sort `Tm(G, arrow(A, B))` survived parsing.
        ops = t.ops
        lam = next(op for op in ops if op["name"] == "lam")
        assert isinstance(lam["output"], dict)
        assert lam["output"]["name"] == "Tm"

    def test_theory_to_json_round_trip_via_from_dict_json(self) -> None:
        original = panproto.create_theory(
            {
                "name": "Roundtrip",
                "extends": [],
                "sorts": [{"name": "A", "params": [], "kind": "Structural"}],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        emitted = original.to_json()
        recovered = panproto.Theory.from_dict_json(emitted)
        assert recovered.to_dict() == original.to_dict()

    def test_theory_to_yaml_round_trip_via_from_dict_yaml(self) -> None:
        # YAML round-trip symmetric to the JSON pair. The flat shape is
        # the supported round-trip surface; the DSL surfaces (from_json
        # / from_yaml / from_nickel) are one-way compile paths.
        original = panproto.create_theory(
            {
                "name": "YamlRoundtrip",
                "extends": [],
                "sorts": [{"name": "A", "params": [], "kind": "Structural"}],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        emitted = original.to_yaml()
        assert isinstance(emitted, str) and emitted, "to_yaml emitted empty payload"
        recovered = panproto.Theory.from_dict_yaml(emitted)
        assert recovered.to_dict() == original.to_dict()

    def test_theory_from_yaml(self) -> None:
        src = (
            "id: dev.panproto.test.yaml\n"
            "description: A YAML theory.\n"
            "theory: ThYaml\n"
            "sorts:\n"
            "  - name: A\n"
            "    params: []\n"
            "ops: []\n"
            "equations: []\n"
        )
        t = panproto.Theory.from_yaml(src)
        assert t.name == "ThYaml"

    def test_theory_from_json_rejects_non_theory_body(self) -> None:
        # A bundle document compiles to multiple theories and cannot
        # collapse to a single `Theory`; from_json must reject it
        # rather than silently picking one.
        bundle = json.dumps(
            {
                "id": "x",
                "description": "bundle",
                "bundle": "b",
                "theories": [],
            }
        )
        with pytest.raises(panproto.GatError):
            panproto.Theory.from_json(bundle)

    def test_theory_builder_simple(self) -> None:
        # Mirrors the SchemaBuilder / MigrationBuilder fluent surface for
        # users who'd rather declare a theory line-by-line than build a
        # nested dict literal.
        t = (
            panproto.TheoryBuilder("upt")
            .sort("pitch")
            .sort("interval")
            .op("transpose", ["pitch", "interval"], "pitch", input_names=["p", "i"])
            .op("zero", [], "interval")
            .eq("transpose_zero", "transpose(p, zero())", "p")
            .build()
        )
        assert t.name == "upt"
        assert t.sort_count == 2
        assert t.op_count == 2
        assert t.eq_count == 1

    def test_theory_builder_round_trips_through_to_json(self) -> None:
        # The fluent builder emits the same flat panproto_gat::Theory
        # shape that to_json / from_dict_json round-trip through.
        original = (
            panproto.TheoryBuilder("Roundtrip")
            .sort("A")
            .op("id", ["A"], "A", input_names=["x"])
            .build()
        )
        recovered = panproto.Theory.from_dict_json(original.to_json())
        assert recovered.to_dict() == original.to_dict()

    def test_theory_builder_accepts_dependent_sorts(self) -> None:
        # Dependent sort syntax (e.g. `Tm(arrow(a, b))`) goes through
        # the same panproto-theory-dsl term parser as the JSON / YAML /
        # Nickel surfaces, so the fluent builder gets dependent sorts
        # for free.
        t = (
            panproto.TheoryBuilder("STLC")
            .sort("Ty")
            .sort("Tm")
            .op("arrow", ["Ty", "Ty"], "Ty", input_names=["a", "b"])
            .op(
                "lam",
                ["Ty", "Ty", "Tm(b)"],
                "Tm(arrow(a, b))",
                input_names=["a", "b", "body"],
            )
            .build()
        )
        lam = next(o for o in t.ops if o["name"] == "lam")
        # `lam`'s output sort must be the dependent sort `Tm(arrow(a, b))`,
        # not collapsed to a bare `Tm`.
        out = lam["output"]
        assert isinstance(out, dict)
        assert out["name"] == "Tm"
        # Last input is `Tm(b)` — also a dependent sort, second arg of
        # the (name, sort, implicit) triple.
        # A triple crosses as a Python tuple rather than a list, so this
        # narrows on both and indexes what they share.
        inputs = lam["inputs"]
        assert isinstance(inputs, (list, tuple))
        body_input = inputs[-1]
        assert isinstance(body_input, (list, tuple))
        assert isinstance(body_input[1], dict)
        assert obj(body_input[1])["name"] == "Tm"

    def test_theory_builder_op_validates_input_names(self) -> None:
        # When the caller passes input_names, it must be the same length
        # as inputs; mismatch raises GatError rather than silently
        # truncating or padding.
        with pytest.raises(panproto.GatError):
            (
                panproto.TheoryBuilder("Bad")
                .sort("A")
                .op("f", ["A", "A"], "A", input_names=["x"])
                .build()
            )


# ---------------------------------------------------------------------------
# VCS
# ---------------------------------------------------------------------------


class TestVcs:
    """Tests for schematic version control."""

    def test_create_repository(self) -> None:
        repo = panproto.VcsRepository()
        assert repo is not None

    def test_add_schema(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        schema = b.build()

        repo = panproto.VcsRepository()
        oid = repo.add(schema)
        assert isinstance(oid, str)
        assert len(oid) == 64  # blake3 hex

    def test_repr(self) -> None:
        repo = panproto.VcsRepository()
        assert "in-memory" in repr(repo)


# ---------------------------------------------------------------------------
# Errors
# ---------------------------------------------------------------------------


class TestErrors:
    """Tests for the exception hierarchy."""

    def test_panproto_error_is_exception(self) -> None:
        assert issubclass(panproto.PanprotoError, Exception)

    def test_schema_validation_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.SchemaValidationError, panproto.PanprotoError)

    def test_migration_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.MigrationError, panproto.PanprotoError)

    def test_lens_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.LensError, panproto.PanprotoError)

    def test_expr_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.ExprError, panproto.PanprotoError)

    def test_gat_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.GatError, panproto.PanprotoError)

    def test_vcs_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.VcsError, panproto.PanprotoError)

    def test_io_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.IoError, panproto.PanprotoError)

    def test_check_error_is_panproto_error(self) -> None:
        assert issubclass(panproto.CheckError, panproto.PanprotoError)

    def test_wasm_error_is_alias(self) -> None:
        assert panproto.WasmError is panproto.PanprotoError

    def test_schema_validation_error_catchable(self) -> None:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        with pytest.raises(panproto.SchemaValidationError):
            b.vertex("x", "BOGUS")

    def test_expr_error_catchable(self) -> None:
        with pytest.raises(panproto.ExprError):
            panproto.parse_expr("@@@")

    def test_key_error_for_unknown_protocol(self) -> None:
        with pytest.raises(KeyError):
            panproto.get_builtin_protocol("nope")


# ---------------------------------------------------------------------------
# Vertex / Edge / Constraint types
# ---------------------------------------------------------------------------


class TestVertexEdgeConstraint:
    """Tests for the Vertex, Edge, and Constraint wrapper types."""

    @pytest.fixture
    def schema(self) -> panproto.Schema:
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("t", "object")
        b.vertex("c", "string")
        b.edge("t", "c", "prop", "col")
        b.constraint("c", "format", "at-uri")
        return b.build()

    def test_vertex_id(self, schema: panproto.Schema) -> None:
        v = schema.vertex("t")
        assert v is not None
        assert v.id == "t"

    def test_vertex_kind(self, schema: panproto.Schema) -> None:
        v = schema.vertex("t")
        assert v is not None
        assert v.kind == "object"

    def test_vertex_repr(self, schema: panproto.Schema) -> None:
        v = schema.vertex("t")
        assert v is not None
        assert "object" in repr(v)

    def test_edge_src_tgt_kind(self, schema: panproto.Schema) -> None:
        edges = schema.edges
        assert len(edges) == 1
        e = edges[0]
        assert e.src == "t"
        assert e.tgt == "c"
        assert e.kind == "prop"
        assert e.name == "col"

    def test_edge_repr(self, schema: panproto.Schema) -> None:
        e = schema.edges[0]
        assert "prop" in repr(e)

    def test_constraint_sort_value(self, schema: panproto.Schema) -> None:
        cs = schema.constraints_for("c")
        assert len(cs) == 1
        assert cs[0].sort == "format"
        assert cs[0].value == "at-uri"

    def test_constraint_repr(self, schema: panproto.Schema) -> None:
        c = schema.constraints_for("c")[0]
        assert "format" in repr(c)


# ---------------------------------------------------------------------------
# Lexicon parsing + schema-to-theory
# ---------------------------------------------------------------------------

# A minimal `pub.layers.*`-style record lexicon exercising value-kind
# fields (string / integer / boolean), a refined string (`format`), an
# array, and a reference to a sibling def.
LEXICON: dict[str, JsonValue] = {
    "lexicon": 1,
    "id": "pub.layers.example",
    "defs": {
        "main": {
            "type": "record",
            "key": "tid",
            "record": {
                "type": "object",
                "required": ["title", "count"],
                "properties": {
                    "title": {"type": "string", "maxLength": 100},
                    "count": {"type": "integer"},
                    "enabled": {"type": "boolean"},
                    "createdAt": {"type": "string", "format": "datetime"},
                    "tags": {"type": "array", "items": {"type": "string"}},
                    "author": {"type": "ref", "ref": "#profile"},
                },
            },
        },
        "profile": {
            "type": "object",
            "required": ["handle"],
            "properties": {"handle": {"type": "string"}},
        },
    },
}


class TestLexiconParsing:
    """Tests for `parse_atproto_lexicon`, `parse_schema_document`, and the
    schema-to-theory bridge (`theory_of` / `Schema.theory`)."""

    @pytest.fixture
    def schema(self) -> panproto.Schema:
        return panproto.parse_atproto_lexicon(LEXICON)

    def test_parse_from_dict(self, schema: panproto.Schema) -> None:
        assert schema.protocol == "atproto"
        assert schema.vertex_count > 0
        assert schema.edge_count > 0

    def test_parse_from_str_matches_dict(self, schema: panproto.Schema) -> None:
        from_str = panproto.parse_atproto_lexicon(json.dumps(LEXICON))
        assert from_str.vertex_count == schema.vertex_count
        assert from_str.edge_count == schema.edge_count

    def test_parsed_schema_validates_against_builtin(self, schema: panproto.Schema) -> None:
        # The issue's acceptance criterion: a parsed lexicon Schema
        # validates against the builtin atproto protocol.
        proto = panproto.get_builtin_protocol("atproto")
        assert schema.validate(proto) == []

    def test_invalid_json_string_raises_value_error(self) -> None:
        with pytest.raises(ValueError, match="not valid JSON"):
            panproto.parse_atproto_lexicon("{ not json")

    def test_missing_defs_raises_schema_validation_error(self) -> None:
        with pytest.raises(panproto.SchemaValidationError):
            panproto.parse_atproto_lexicon({"lexicon": 1, "id": "x"})

    def test_schema_classmethod_matches_function(self, schema: panproto.Schema) -> None:
        via_classmethod = panproto.Schema.from_atproto_lexicon(LEXICON)
        assert via_classmethod.vertex_count == schema.vertex_count

    def test_parse_schema_document_dispatch(self, schema: panproto.Schema) -> None:
        via_generic = panproto.parse_schema_document("atproto", LEXICON)
        assert via_generic.vertex_count == schema.vertex_count

    def test_parse_schema_document_unknown_protocol_raises(self) -> None:
        with pytest.raises(ValueError, match="no document parser"):
            panproto.parse_schema_document("nonexistent", LEXICON)

    def test_parse_schema_bundle_resolves_cross_document_ref(self) -> None:
        """A ref into a sibling document reaches that def's own fields.

        Parsed alone, ``referring`` cannot type its cross-document ref
        target, so the target carries no fields; bundling the two
        documents resolves it.
        """
        referring: dict[str, JsonValue] = {
            "lexicon": 1,
            "id": "local.bundle.referring",
            "defs": {
                "main": {
                    "type": "record",
                    "key": "tid",
                    "record": {
                        "type": "object",
                        "required": ["anchor"],
                        "properties": {
                            "anchor": {
                                "type": "ref",
                                "ref": "local.bundle.defs#boundingBox",
                            }
                        },
                    },
                }
            },
        }
        referenced: dict[str, JsonValue] = {
            "lexicon": 1,
            "id": "local.bundle.defs",
            "defs": {
                "boundingBox": {
                    "type": "object",
                    "required": ["x"],
                    "properties": {"x": {"type": "integer"}},
                }
            },
        }

        alone = panproto.parse_schema_document("atproto", referring)
        bundled = panproto.parse_schema_bundle("atproto", [referring, referenced])

        # Resolution adds the referenced def's own structure, so the
        # bundle carries strictly more vertices than the lone document.
        assert bundled.vertex_count > alone.vertex_count

    def test_parse_schema_bundle_single_document_matches_document_parse(self) -> None:
        bundled = panproto.parse_schema_bundle("atproto", [LEXICON])
        direct = panproto.parse_schema_document("atproto", LEXICON)
        assert bundled.vertex_count == direct.vertex_count
        assert bundled.edge_count == direct.edge_count

    def test_parse_schema_bundle_project_partitions_and_lifts_cross_refs(self) -> None:
        referring: dict[str, JsonValue] = {
            "lexicon": 1,
            "id": "local.bundle.referring",
            "defs": {
                "main": {
                    "type": "record",
                    "key": "tid",
                    "record": {
                        "type": "object",
                        "required": ["anchor"],
                        "properties": {
                            "anchor": {
                                "type": "ref",
                                "ref": "local.bundle.defs#boundingBox",
                            }
                        },
                    },
                }
            },
        }
        referenced: dict[str, JsonValue] = {
            "lexicon": 1,
            "id": "local.bundle.defs",
            "defs": {
                "boundingBox": {
                    "type": "object",
                    "required": ["x"],
                    "properties": {"x": {"type": "integer"}},
                }
            },
        }
        project = panproto.parse_schema_bundle_project(
            "atproto",
            [("referring.json", referring), ("defs.json", referenced)],
        )

        # One schema per document, keyed by path.
        assert set(project.file_paths()) == {"referring.json", "defs.json"}
        files = dict(project.files())
        assert files["defs.json"].vertex_count >= 1

        # The cross-document ref is lifted into a path-prefixed cross-file
        # edge on the referencing file, not left inside its schema.
        cross = project.cross_file_edges()
        assert "referring.json" in cross
        edge = obj(arr(cross["referring.json"])[0])
        assert edge["kind"] == "ref"
        assert text(edge["src"]).startswith("referring.json::")
        assert text(edge["tgt"]).startswith("defs.json::")

    def test_repository_add_project_stages_per_file_tree(self, tmp_path: Path) -> None:
        referenced: dict[str, JsonValue] = {
            "lexicon": 1,
            "id": "local.bundle.defs",
            "defs": {
                "target": {
                    "type": "object",
                    "properties": {"value": {"type": "string"}},
                }
            },
        }

        def referring(*, required: bool) -> dict[str, JsonValue]:
            record: dict[str, JsonValue] = {
                "type": "object",
                "properties": {
                    "target": {
                        "type": "ref",
                        "ref": "local.bundle.defs#target",
                    }
                },
            }
            if required:
                record["required"] = ["target"]
            return {
                "lexicon": 1,
                "id": "local.bundle.referring",
                "defs": {
                    "main": {
                        "type": "record",
                        "key": "tid",
                        "record": record,
                    }
                },
            }

        repo = panproto.Repository.init(str(tmp_path / "repo"))
        first = panproto.parse_schema_bundle_project(
            "atproto",
            [("referring.json", referring(required=False)), ("defs.json", referenced)],
        )
        first_index = repo.add_project(first, skip_verify=True)
        first_root = obj(first_index["staged"])["schema_id"]
        # A stage left pending by skip_verify needs the matching
        # commit-time override; this test is about per-file tree reuse,
        # not about verification.
        repo.commit("first", "alice <a@example.com>", skip_verify=True)

        second = panproto.parse_schema_bundle_project(
            "atproto",
            [("referring.json", referring(required=True)), ("defs.json", referenced)],
        )
        second_index = repo.add_project(second, skip_verify=True)
        assert obj(second_index["staged"])["schema_id"] != first_root
        assert obj(second_index["staged"])["migration_id"] is not None

    def test_parse_schema_bundle_unknown_protocol_raises(self) -> None:
        with pytest.raises((ValueError, panproto.SchemaValidationError), match="no bundle parser"):
            panproto.parse_schema_bundle("nonexistent", [LEXICON])

    def test_theory_shape_mirrors_schema(self, schema: panproto.Schema) -> None:
        theory = panproto.theory_of(schema)
        assert theory.sort_count == schema.vertex_count
        assert theory.op_count == schema.edge_count

    def test_theory_default_name_is_protocol(self, schema: panproto.Schema) -> None:
        assert panproto.theory_of(schema).name == "atproto"

    def test_theory_custom_name(self, schema: panproto.Schema) -> None:
        assert schema.theory("MyRecord").name == "MyRecord"

    def test_theory_of_matches_method(self, schema: panproto.Schema) -> None:
        assert panproto.theory_of(schema).sort_count == schema.theory().sort_count

    def test_theory_preserves_value_kinds(self, schema: panproto.Schema) -> None:
        # Vertices whose kind names a primitive value kind carry that kind
        # onto the theory sort, using the existing SortKind::Val vocabulary.
        kinds = [sort["kind"] for sort in schema.theory().sorts]
        assert {"Val": "Str"} in kinds
        assert {"Val": "Int"} in kinds
        assert {"Val": "Bool"} in kinds

    def test_refined_scalar_lives_on_schema_constraint(self, schema: panproto.Schema) -> None:
        # The theory vocabulary cannot distinguish `datetime` from a plain
        # string, so the refinement rides the schema's `format` constraint
        # (which `parse_atproto_lexicon` populates) rather than the theory.
        formats = [
            c.value
            for v in schema.vertices
            for c in schema.constraints_for(v.id)
            if c.sort == "format"
        ]
        assert "datetime" in formats

    def test_reference_edge_distinguished_on_schema(self, schema: panproto.Schema) -> None:
        # Reference-versus-containment lives on `Edge.kind`: the `author`
        # ref produces a `ref` edge, distinct from the `prop` edges.
        edge_kinds = {e.kind for e in schema.edges}
        assert "ref" in edge_kinds
        assert "prop" in edge_kinds


# ---------------------------------------------------------------------------
# Repository data access and annotated tags
# ---------------------------------------------------------------------------


class TestRepositoryDataAccess:
    """Read-only committed-data access and annotated-tag round-trip."""

    @staticmethod
    def _schema(*fields: tuple[str, str]) -> panproto.Schema:
        """A small atproto schema: a `rec` object with one prop per field."""
        proto = panproto.get_builtin_protocol("atproto")
        b = proto.schema()
        b.vertex("rec", "object")
        for name, kind in fields:
            b.vertex(name, kind)
            b.edge("rec", name, "prop", name)
        return b.build()

    def test_data_at_empty_for_data_less_commit(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("schema", "alice <a@example.com>")
        # A commit that records no data sets reads back as an empty list,
        # not an error.
        assert repo.data_at("HEAD") == []

    def test_add_skip_verify_leaves_stage_pending(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("v1", "alice <a@example.com>")

        # skip_verify stages without running GAT migration validation:
        # the derived migration is still recorded, but the stage is left
        # pending.
        idx = repo.add(self._schema(("a", "integer"), ("b", "string")), skip_verify=True)
        assert obj(idx["staged"])["validation"] == "pending"
        assert obj(idx["staged"])["migration_id"] is not None

        # A default commit refuses the pending stage. "Not checked" and
        # "checked and passed" are different states and only the second
        # is a pass, so skipping the check at stage time is not on its
        # own enough to commit.
        with pytest.raises(panproto.VcsError, match="has not been validated"):
            repo.commit("v2", "alice <a@example.com>")
        repo.commit("v2", "alice <a@example.com>", skip_verify=True)

        # The default add still runs validation (not pending).
        idx = repo.add(self._schema(("a", "integer"), ("b", "string"), ("c", "string")))
        assert obj(idx["staged"])["validation"] == "valid"

    def test_data_at_reads_committed_data_without_moving_head(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("schema", "alice <a@example.com>")

        data_file = tmp_path / "data.json"
        data_file.write_text('[{"a": 1}, {"a": 2}, {"a": 3}]')
        repo.add_data(str(data_file))
        # Evolve the schema so the data commit carries a delta to record.
        repo.add(self._schema(("a", "integer"), ("b", "string")))
        cid = repo.commit("add data", "alice <a@example.com>")

        before = repo.head()
        datasets = repo.data_at("HEAD")
        assert len(datasets) == 1
        ds = datasets[0]
        assert ds["record_count"] == 3
        # A data set stores the records lifted through its schema, in
        # the MessagePack encoding every reader of one decodes, not the
        # source file's own bytes. Staging raw bytes meant a set added
        # this way could not be read by the migration path at all.
        assert isinstance(ds["data"], bytes)
        assert ds["data"], "the lifted records are stored"
        assert b'"a": 1' not in ds["data"], "not the source file's bytes"
        assert isinstance(ds["schema_id"], str)
        assert len(ds["schema_id"]) == 64

        # Reading committed data must not disturb the checkout.
        assert repo.head() == before
        # The ref resolves by branch name and full commit id, too.
        assert len(repo.data_at("main")) == 1
        assert len(repo.data_at(cid)) == 1
        assert repo.resolve_ref(cid[:12]) == cid
        assert len(repo.data_at(cid[:12])) == 1
        assert len(repo.decoded_data_at(cid[:12])) == 1

    def test_commit_prefix_errors_and_object_kind(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        commit_id = repo.commit("schema", "alice <a@example.com>")

        with pytest.raises(panproto.VcsError, match="at least 4 hexadecimal"):
            repo.resolve_ref(commit_id[:3])
        with pytest.raises(panproto.VcsError, match="malformed object-id prefix"):
            repo.resolve_ref("123z")
        with pytest.raises(panproto.VcsError, match="object-id prefix not found"):
            repo.resolve_ref("deadbeefdead")

        schema_id = repo.log()[0]["schema_id"]
        assert isinstance(schema_id, str)
        with pytest.raises(panproto.VcsError, match="expected commit object"):
            repo.resolve_ref(schema_id[:12])

    def test_full_id_head_branch_and_tag_precedence(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        commit_id = repo.commit("schema", "alice <a@example.com>")
        repo.create_branch("abc", commit_id)
        repo.create_tag("nothex", commit_id)

        assert repo.resolve_ref(commit_id) == commit_id
        assert repo.resolve_ref("HEAD") == commit_id
        assert repo.resolve_ref("abc") == commit_id
        assert repo.resolve_ref("nothex") == commit_id

    def test_ambiguous_commit_prefix_raises(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        first = repo.commit("schema", "alice <a@example.com>")
        by_prefix = {first[:4]: first}
        ambiguous = None
        for nonce in range(10_000):
            commit_id = repo.amend(f"schema {nonce}", "alice <a@example.com>")
            prefix = commit_id[:4]
            if prefix in by_prefix:
                ambiguous = prefix
                break
            by_prefix[prefix] = commit_id

        assert ambiguous is not None, "10,000 commits produced no four-character collision"
        with pytest.raises(panproto.VcsError, match="ambiguous object-id prefix"):
            repo.resolve_ref(ambiguous)

    def test_data_at_unknown_ref_raises(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("schema", "alice <a@example.com>")
        with pytest.raises(panproto.VcsError):
            repo.data_at("no-such-ref")

    def test_decoded_data_at_returns_source_json_values(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("schema", "alice <a@example.com>")
        data_file = tmp_path / "records.json"
        data_file.write_text('[{"a": 1}, {"a": 2}]')
        repo.add_data(str(data_file), key="records-key")
        commit_id = repo.commit("data", "alice <a@example.com>")

        datasets = repo.decoded_data_at(commit_id)

        assert datasets == [
            {
                "schema_id": datasets[0]["schema_id"],
                "records": [{"a": 1}, {"a": 2}],
                "record_count": 2,
                "key": "records-key",
            }
        ]

    def test_log_reports_the_stored_commit_id(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        commit_id = repo.commit("schema", "alice <a@example.com>")

        assert repo.log()[0]["id"] == commit_id

    def test_create_annotated_tag_param_order_and_return(self, tmp_path: Path) -> None:
        # The runtime order is (name, commit_id, author, message) and the
        # call returns the new tag object id, which the stub must reflect.
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        cid = repo.commit("schema", "alice <a@example.com>")

        tid = repo.create_annotated_tag("v2", cid, "Tagger <t@example.com>", "release two")
        assert isinstance(tid, str)
        assert len(tid) == 64

        tag = repo.read_annotated_tag(tid)
        # Author landed in `tagger` and message in `message`: not transposed.
        assert tag["tagger"] == "Tagger <t@example.com>"
        assert tag["message"] == "release two"

    def test_commit_data_only_change(self, tmp_path: Path) -> None:
        # A data-only stage (no schema change) commits instead of raising
        # NothingStaged, so commit and has_staged() agree.
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("schema", "alice <a@example.com>")

        data_file = tmp_path / "rec.json"
        data_file.write_text('[{"a": 1}, {"a": 2}]')
        repo.add_data(str(data_file), key="at://rec/1")
        assert repo.has_staged() is True

        # A data-only stage commits; it does not raise VcsError("nothing staged").
        repo.commit("data only", "alice <a@example.com>")

        datasets = repo.data_at("HEAD")
        assert len(datasets) == 1
        assert datasets[0]["record_count"] == 2
        assert datasets[0]["key"] == "at://rec/1"

    def test_add_data_key_defaults_to_path(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("a", "integer")))
        repo.commit("schema", "alice <a@example.com>")

        data_file = tmp_path / "rec.json"
        data_file.write_text('[{"a": 1}]')
        repo.add_data(str(data_file))  # no explicit key
        repo.commit("data", "alice <a@example.com>")

        # With no caller key, the source path is the key.
        assert repo.data_at("HEAD")[0]["key"] == str(data_file)

    def test_add_data_can_select_an_exact_persisted_schema(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))

        config_idx = repo.add(self._schema(("configuration", "string")))
        config_schema_id = obj(config_idx["staged"])["schema_id"]
        config1 = tmp_path / "p1-config.json"
        config1.write_text('[{"configuration": "one"}]')
        repo.add_data(str(config1), key="p1:configuration")

        record_idx = repo.add(self._schema(("value", "integer")))
        record_schema_id = obj(record_idx["staged"])["schema_id"]
        record1 = tmp_path / "p1-record.json"
        record1.write_text('[{"value": 1}]')
        repo.add_data(str(record1), key="p1")
        first = repo.commit("p1", "test")

        head_before = repo.head()
        config2 = tmp_path / "p2-config.json"
        config2.write_text('[{"configuration": "two"}]')
        idx = repo.add_data(str(config2), key="p2:configuration", schema_id=str(config_schema_id))
        assert repo.head() == head_before
        assert idx["staged"] is None
        staged_data = idx["staged_data"]
        assert isinstance(staged_data, list)
        assert obj(staged_data[0])["schema_id"] == config_schema_id

        record2 = tmp_path / "p2-record.json"
        record2.write_text('[{"value": 2}]')
        repo.add_data(str(record2), key="p2")
        second = repo.commit("p2", "test")
        data = repo.data_at(second)
        assert [(item["key"], item["schema_id"]) for item in data] == [
            ("p2:configuration", config_schema_id),
            ("p2", record_schema_id),
        ]

        config3 = tmp_path / "p3-config.json"
        config3.write_text('[{"configuration": "three"}]')
        repo.add_data(str(config3), key="p3:configuration", schema_id=str(config_schema_id))
        record3 = tmp_path / "p3-record.json"
        record3.write_text('[{"value": 3}]')
        repo.add_data(str(record3), key="p3")
        third = repo.commit("p3", "test")

        assert repo.blame_vertex(third, "value")["commit_id"] == first
        repo.gc()
        assert len(repo.decoded_data_at(third)) == 2

    def test_add_data_schema_id_has_typed_boundary_errors(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(("configuration", "string")))
        head = repo.commit("schema", "test")
        data = tmp_path / "config.json"
        data.write_text('[{"configuration": "current"}]')

        with pytest.raises(ValueError, match="invalid object id"):
            repo.add_data(str(data), schema_id="not-an-object-id")
        with pytest.raises(panproto.VcsError, match="object not found"):
            repo.add_data(str(data), schema_id="0" * 64)
        with pytest.raises(panproto.VcsError, match="expected file_schema or schema_tree"):
            repo.add_data(str(data), schema_id=head)

        assert repo.index()["staged_data"] == []


class TestRepositoryCustomProtocols:
    """A repository stages the protocol a schema was built with."""

    @staticmethod
    def _protocol(
        name: str,
        constraint_sorts: list[str] | None = None,
        constraint_semantics: dict[str, JsonValue] | None = None,
    ) -> panproto.Protocol:
        theory = panproto.create_theory(
            {
                "name": f"{name}Theory",
                "extends": [],
                "sorts": [],
                "ops": [],
                "eqs": [],
                "directed_eqs": [],
                "policies": [],
            }
        )
        return panproto.Protocol.from_theories(
            name,
            theory,
            obj_kinds=["object", "field"],
            edge_rules=[{"edge_kind": "prop", "src_kinds": ["object"], "tgt_kinds": ["field"]}],
            constraint_sorts=constraint_sorts,
            constraint_semantics=constraint_semantics,
        )

    @staticmethod
    def _schema(
        protocol: panproto.Protocol, constraints: dict[str, str] | None = None
    ) -> panproto.Schema:
        builder = protocol.schema()
        builder.vertex("r", "object")
        builder.vertex("r.a", "field")
        builder.edge("r", "r.a", "prop", "a")
        for sort, value in (constraints or {}).items():
            builder.constraint("r.a", sort, value)
        return builder.build()

    @staticmethod
    def _record(tmp_path: Path, text: str = '{"a": "abc"}') -> str:
        path = tmp_path / "record.json"
        path.write_text(text)
        return str(path)

    @staticmethod
    def _fresh_process(code: str, *args: str) -> str:
        done = subprocess.run(
            [sys.executable, "-c", f"import sys, panproto\n{code}", *args],
            capture_output=True,
            text=True,
            check=False,
        )
        assert done.returncode == 0, done.stderr
        return done.stdout.strip()

    def test_add_stages_the_protocol_the_schema_was_built_with(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        index = repo.add(self._schema(self._protocol("PyCustomAdd")))
        assert list(obj(index["staged_protocols"])) == ["PyCustomAdd"]
        repo.add_data(self._record(tmp_path), "k")
        repo.commit("data", "a")
        assert repo.decoded_data_at("HEAD")[0]["records"] == [{"a": "abc"}]
        assert (
            repo.data_at("HEAD")[0]["protocol_id"] == obj(index["staged_protocols"])["PyCustomAdd"]
        )

    def test_a_protocol_its_name_already_means_is_not_staged(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        builder = panproto.get_builtin_protocol("json-schema").schema()
        builder.vertex("r", "object")
        assert repo.add(builder.build())["staged_protocols"] == {}
        repo.clear_index()
        protocol = self._protocol("PyCustomOnce")
        repo.add(self._schema(protocol))
        repo.commit("schema", "a")
        assert repo.add(self._schema(protocol, {"note": "x"}))["staged_protocols"] == {}

    def test_an_unchanged_schema_still_stages_its_protocol(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(self._protocol("PyCustomChange")))
        repo.commit("schema", "a")
        changed = self._protocol("PyCustomChange", constraint_sorts=["note"])
        with pytest.raises(panproto.VcsError, match="no changes detected"):
            repo.add(self._schema(changed))
        assert list(obj(repo.index()["staged_protocols"])) == ["PyCustomChange"]

    def test_two_protocols_of_one_name_are_told_apart(self, tmp_path: Path) -> None:
        # The schema stages the protocol it was built under, not the latest
        # one of that name in the process.
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        first = self._schema(
            self._protocol("PyCustomTwin", ["note"], {"note": "annotation"}), {"note": "x"}
        )
        self._schema(self._protocol("PyCustomTwin", ["note"]), {"note": "x"})
        repo.add(first)
        repo.add_data(self._record(tmp_path), "k")

    def test_a_second_handle_stages_and_reads(self, tmp_path: Path) -> None:
        path = str(tmp_path / "repo")
        repo = panproto.Repository.init(path)
        other = panproto.Repository.open(path)
        repo.add(self._schema(self._protocol("PyCustomHandle")))
        other.add_data(self._record(tmp_path), "k")
        other.commit("data", "a")
        assert repo.decoded_data_at("HEAD")[0]["records"] == [{"a": "abc"}]

    def test_a_fresh_process_stages_and_reads(self, tmp_path: Path) -> None:
        path = str(tmp_path / "repo")
        repo = panproto.Repository.init(path)
        repo.add(self._schema(self._protocol("PyCustomFresh")))
        record = self._record(tmp_path)
        repo.add_data(record, "first")
        repo.commit("first", "a")
        out = self._fresh_process(
            "r = panproto.Repository.open(sys.argv[1])\n"
            "r.add_data(sys.argv[2], 'second')\n"
            "r.commit('second', 'a')\n"
            "r.add_data(sys.argv[2], 'third')\n"
            "r.commit('third', 'a')\n"
            "print(r.decoded_data_at('HEAD')[0]['records'])",
            path,
            record,
        )
        assert out == "[{'a': 'abc'}]"

    def test_a_fresh_process_reads_data_of_several_protocols(self, tmp_path: Path) -> None:
        path = str(tmp_path / "repo")
        repo = panproto.Repository.init(path)
        record = self._record(tmp_path)
        for name in ("PyCustomOne", "PyCustomTwo"):
            repo.add(self._schema(self._protocol(name), {}))
            repo.add_data(record, name)
        repo.commit("both", "a")
        out = self._fresh_process(
            "r = panproto.Repository.open(sys.argv[1])\n"
            "print([d['records'] for d in r.decoded_data_at('HEAD')])",
            path,
        )
        assert out == "[[{'a': 'abc'}], [{'a': 'abc'}]]"

    def test_a_fresh_process_stages_under_each_protocol_of_a_commit(self, tmp_path: Path) -> None:
        path = str(tmp_path / "repo")
        repo = panproto.Repository.init(path)
        record = self._record(tmp_path)
        schema_ids: list[str] = []
        for name in ("PyCustomFirst", "PyCustomSecond"):
            index = repo.add(self._schema(self._protocol(name)))
            schema_ids.append(str(obj(index["staged"])["schema_id"]))
            repo.add_data(record, name)
        repo.commit("both", "a")
        self._fresh_process(
            "r = panproto.Repository.open(sys.argv[1])\n"
            "[r.add_data(sys.argv[2], i, schema_id=i) for i in sys.argv[3:]]",
            path,
            record,
            *schema_ids,
        )

    def test_an_array_with_no_item_edge_is_kept(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(self._protocol("PyCustomArray")))
        repo.add_data(self._record(tmp_path, '{"a": ["one", {"b": [2]}]}'), "k")
        repo.commit("data", "a")
        assert repo.decoded_data_at("HEAD")[0]["records"] == [{"a": ["one", {"b": [2]}]}]

    def test_amend_records_staged_data(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        repo.add(self._schema(self._protocol("PyCustomAmend")))
        repo.commit("schema", "a")
        repo.add_data(self._record(tmp_path), "k")
        repo.amend("schema and data", "a")
        assert [d["key"] for d in repo.decoded_data_at("HEAD")] == ["k"]

    def test_redefining_a_protocol_changes_no_committed_data(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        lenient = self._protocol("PyCustomRedefined", ["note"], {"note": "annotation"})
        repo.add(self._schema(lenient, {"note": "x"}))
        record = self._record(tmp_path)
        repo.add_data(record, "k")
        first = repo.commit("data", "a")
        repo.add_protocol(self._protocol("PyCustomRedefined", ["note"]))
        repo.commit("redefined", "a")
        with pytest.raises(panproto.VcsError, match="no supported meaning"):
            repo.add_data(record, "k")
        assert repo.decoded_data_at(first)[0]["records"] == [{"a": "abc"}]

    def test_a_schema_without_its_protocol_needs_one_staged(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        protocol = self._protocol("PyCustomBare")
        repo.add(panproto.Schema.from_json(self._schema(protocol).to_json()))
        record = self._record(tmp_path)
        with pytest.raises(panproto.VcsError, match=r"unknown protocol.*PyCustomBare"):
            repo.add_data(record, "k")
        repo.add_protocol(protocol)
        repo.add_data(record, "k")

    def test_add_protocol_is_recorded(self, tmp_path: Path) -> None:
        path = str(tmp_path / "repo")
        repo = panproto.Repository.init(path)
        document = json.loads(self._schema(self._protocol("PyCustomSource")).to_json())
        document["protocol"] = "PyCustomStage"
        repo.add(panproto.Schema.from_json(json.dumps(document)))
        index = repo.add_protocol(self._protocol("PyCustomStage"))
        assert list(obj(index["staged_protocols"])) == ["PyCustomStage"]
        repo.commit("schema", "a")
        self._fresh_process(
            "panproto.Repository.open(sys.argv[1]).add_data(sys.argv[2], 'k')",
            path,
            self._record(tmp_path),
        )

    def test_constraint_semantics_reach_validation(self, tmp_path: Path) -> None:
        repo = panproto.Repository.init(str(tmp_path / "repo"))
        record = self._record(tmp_path)
        unread = self._protocol("PyCustomUnread", constraint_sorts=["note"])
        repo.add(self._schema(unread, {"note": "x"}))
        with pytest.raises(panproto.VcsError, match="no supported meaning"):
            repo.add_data(record, "k")
        repo.clear_index()
        read = self._protocol(
            "PyCustomRead",
            constraint_sorts=["note"],
            constraint_semantics={"note": "annotation"},
        )
        repo.add(self._schema(read, {"note": "x"}))
        repo.add_data(record, "k")


# ---------------------------------------------------------------------------
# emit_pretty: relocated (grafted) subtree separation
# ---------------------------------------------------------------------------


class TestEmitPrettyGraft:
    """A parsed subtree grafted beside another statement must not concatenate."""

    def test_grafted_class_separates_from_sibling(self) -> None:
        import ast

        reg = panproto.AstParserRegistry()
        if "python" not in reg.protocol_names():
            import pytest

            pytest.skip("python grammar not built into this wheel")

        proto = panproto.Protocol.from_theories(
            name="python", schema_theory="python", obj_kinds=[]
        )
        src = (
            b"class A:\n    def m(self):\n        return self.x.y(1 + 2)\n"
            b"\ndef f():\n    return 2\n"
        )
        parsed = reg.parse_with_protocol("python", src, "src.py")

        # Standalone round-trip is valid Python (the consistent case the
        # relocation handling must not disturb).
        ast.parse(reg.emit_pretty("python", parsed).decode())

        # Collect the class_definition subtree.
        class_root = next(v.id for v in parsed.vertices if v.kind == "class_definition")
        kind_of = {v.id: v.kind for v in parsed.vertices}
        seen = {class_root}
        frontier = [class_root]
        while frontier:
            s = frontier.pop()
            for e in parsed.edges:
                if e.src == s and e.tgt not in seen:
                    seen.add(e.tgt)
                    frontier.append(e.tgt)

        # Graft the class onto a fresh module beside a hand-built `def f()`.
        sb = proto.schema()
        sb.vertex("mod", "module")
        id_map: dict[str, str] = {}
        for i, old in enumerate(seen):
            new = f"g_{i}"
            id_map[old] = new
            sb.vertex(new, kind_of[old])
            for c in parsed.constraints_for(old):
                sb.constraint(new, c.sort, c.value)
        for e in parsed.edges:
            if e.src in id_map and e.tgt in id_map:
                sb.edge(id_map[e.src], id_map[e.tgt], e.kind)
        sb.edge("mod", id_map[class_root], "child_of")

        sb.vertex("f", "function_definition")
        sb.vertex("f_name", "identifier")
        sb.constraint("f_name", "literal-value", "f")
        sb.vertex("f_params", "parameters")
        sb.vertex("f_body", "block")
        sb.vertex("f_ret", "return_statement")
        sb.vertex("f_two", "integer")
        sb.constraint("f_two", "literal-value", "2")
        sb.edge("f_ret", "f_two", "child_of")
        sb.edge("f_body", "f_ret", "child_of")
        sb.edge("f", "f_name", "name")
        sb.edge("f", "f_params", "parameters")
        sb.edge("f", "f_body", "body")
        sb.edge("mod", "f", "child_of")

        out = reg.emit_pretty("python", sb.build()).decode()

        # The grafted class does not run straight into the following def,
        # and the whole module is valid Python.
        assert ")def" not in out, out
        ast.parse(out)


class TestGrammarRegistrationBoundary:
    """A native grammar crosses into the process through one checked door.

    Everything a companion grammar pack hands over arrives as an
    address, and an address is not proof of anything: a null pointer, a
    pointer into an unloaded library, or a length that outruns its
    allocation are undefined behaviour rather than errors. A capsule
    carries a name that can be checked and keeps its provider alive; a
    bare integer carries neither guarantee, and remains only because
    published companion packages send one.
    """

    @staticmethod
    def _capsule(address: int, name: bytes) -> object:
        import ctypes

        new = ctypes.pythonapi.PyCapsule_New
        new.restype = ctypes.py_object
        new.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_void_p]
        return new(ctypes.c_void_p(address), name, None)

    # Kept alive for the duration of a test: the buffer is read through
    # its address, so letting it be collected would be a use-after-free
    # in the test rather than a finding about the code.
    _node_types: object = None

    def _entry(self, **overrides: object) -> dict[str, object]:
        import ctypes

        # Payloads are checked before the language pointer is touched,
        # so a valid `node_types` is what lets a test reach the checks it
        # is actually about.
        self._node_types = ctypes.create_string_buffer(b"[]")
        entry: dict[str, object] = {
            "name": "probe",
            "extensions": ["probe"],
            "language_ptr": 0,
            "node_types_ptr": ctypes.addressof(self._node_types),
            "node_types_len": 2,
        }
        entry.update(overrides)
        return entry

    def _register(self, entry: dict[str, object]) -> list[str]:
        """Construct a registry and return the warnings it emitted.

        A single broken grammar must not take down the construction, so
        a per-grammar failure is a warning; what is asserted is that the
        failure happens at all and says why.
        """
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            panproto._native.AstParserRegistry(extra_grammars=[entry])
        return [str(w.message) for w in caught]

    def test_a_capsule_with_the_wrong_name_is_refused(self) -> None:
        # Only panproto's own companions set this name. A capsule from
        # anywhere else holds a pointer to something else, and
        # dereferencing it as a TSLanguage is undefined behaviour.
        messages = self._register(
            self._entry(language_capsule=self._capsule(0x1234, b"something.else"))
        )
        assert any("not a valid panproto.tree_sitter_language capsule" in m for m in messages), (
            messages
        )

    def test_an_object_that_is_not_a_capsule_is_refused(self) -> None:
        messages = self._register(self._entry(language_capsule=12345))
        assert any("is not a PyCapsule" in m for m in messages), messages

    def test_a_null_language_pointer_is_refused(self) -> None:
        messages = self._register(self._entry(language_ptr=0))
        assert any("language_ptr is null" in m for m in messages), messages

    def test_a_null_payload_with_a_nonzero_length_is_refused(self) -> None:
        # A read through null with a length is a segfault, not an error,
        # so the pairing is checked rather than trusted.
        messages = self._register(
            self._entry(
                language_capsule=self._capsule(0x1234, b"panproto.tree_sitter_language"),
                tags_query_ptr=0,
                tags_query_len=64,
            )
        )
        assert any("tags_query has a null pointer with length 64" in m for m in messages), messages

    def test_registering_the_same_grammar_twice_keeps_the_first(self) -> None:
        # Two companions can advertise one grammar: the umbrella pack
        # overlaps every per-group pack. The second registration must
        # not replace or double-register the first.
        before = set(panproto.available_grammars())
        entry = self._entry(name="python", extensions=["py"])
        with warnings.catch_warnings(record=True):
            warnings.simplefilter("always")
            panproto._native.AstParserRegistry(extra_grammars=[entry, entry])
        assert set(panproto.available_grammars()) == before

    def test_a_refused_grammar_leaves_the_registry_usable(self) -> None:
        # Registration is the last step, so a payload that failed a
        # check leaves the registry as it was rather than half-populated.
        with warnings.catch_warnings(record=True):
            warnings.simplefilter("always")
            reg = panproto._native.AstParserRegistry(extra_grammars=[self._entry(language_ptr=0)])
        assert reg is not None
        assert panproto.available_grammars(), "the built-in grammars survive"
