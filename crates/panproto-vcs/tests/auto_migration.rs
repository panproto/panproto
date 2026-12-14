//! Integration tests exercising auto-morphism components in VCS workflow contexts.
//!
//! These tests combine `panproto_mig` (morphism discovery, chase, overlap),
//! `panproto_schema` (pushout), `panproto_inst` (`Sigma_F`, `Pi_F`), and
//! `panproto_vcs` (rename detection, repository operations) to verify
//! end-to-end migration workflows.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeSet, HashMap, HashSet};

use panproto_gat::Name;
use panproto_inst::value::Value;
use panproto_inst::{BoundaryProtocols, FInstance, Node, WInstance};
use panproto_mig::hom_search::morphism_to_migration;
use panproto_mig::{
    Migration, SearchOptions, compile, dependencies_from_schema, discover_overlap,
    find_best_morphism, lift_wtype, lift_wtype_sigma, saturate_row_existence,
};
use panproto_schema::{Edge, Protocol, Schema, SchemaBuilder, Vertex, schema_pushout};
use panproto_vcs::rename_detect;
use panproto_vcs::{Repository, Store};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn test_protocol() -> Protocol {
    Protocol {
        name: "test".into(),
        schema_theory: "ThTest".into(),
        instance_theory: "ThWType".into(),
        edge_rules: vec![],
        obj_kinds: vec!["object".into(), "string".into(), "integer".into()],
        non_value_kinds: BTreeSet::from([
            "object".to_owned(),
            "string".to_owned(),
            "integer".to_owned(),
        ]),
        constraint_sorts: vec![],
        ..Default::default()
    }
}

fn build_schema(vertices: &[(&str, &str)], edges: &[(&str, &str, &str, &str)]) -> Schema {
    let proto = test_protocol();
    let mut builder = SchemaBuilder::new(&proto);
    for (id, kind) in vertices {
        builder = builder.vertex(id, kind, None::<&str>).unwrap();
    }
    for (src, tgt, kind, name) in edges {
        builder = builder.edge(src, tgt, kind, Some(*name)).unwrap();
    }
    builder.build().unwrap()
}

fn make_edge(src: &str, tgt: &str, kind: &str, name: &str) -> Edge {
    Edge {
        src: src.into(),
        tgt: tgt.into(),
        kind: kind.into(),
        name: Some(name.into()),
    }
}

/// Build a bare `Schema` (without protocol validation) for functor/chase tests.
fn bare_schema(
    vertices: &[(&str, &str)],
    edges: &[Edge],
    required: HashMap<Name, Vec<Edge>>,
) -> Schema {
    let mut vert_map = HashMap::new();
    let mut edge_map = HashMap::new();
    let mut outgoing: HashMap<Name, smallvec::SmallVec<Edge, 4>> = HashMap::new();
    let mut incoming: HashMap<Name, smallvec::SmallVec<Edge, 4>> = HashMap::new();
    let mut between: HashMap<(Name, Name), smallvec::SmallVec<Edge, 2>> = HashMap::new();

    for (id, kind) in vertices {
        vert_map.insert(
            Name::from(*id),
            Vertex {
                id: Name::from(*id),
                kind: Name::from(*kind),
                nsid: None,
            },
        );
    }

    for edge in edges {
        edge_map.insert(edge.clone(), edge.kind.clone());
        outgoing
            .entry(edge.src.clone())
            .or_default()
            .push(edge.clone());
        incoming
            .entry(edge.tgt.clone())
            .or_default()
            .push(edge.clone());
        between
            .entry((edge.src.clone(), edge.tgt.clone()))
            .or_default()
            .push(edge.clone());
    }

    Schema {
        protocol: "test".into(),
        vertices: vert_map,
        edges: edge_map,
        hyper_edges: HashMap::new(),
        constraints: HashMap::new(),
        required,
        nsids: HashMap::new(),
        entries: Vec::new(),
        variants: HashMap::new(),
        orderings: HashMap::new(),
        recursion_points: HashMap::new(),
        spans: HashMap::new(),
        usage_modes: HashMap::new(),
        nominal: HashMap::new(),
        coercions: HashMap::new(),
        mergers: HashMap::new(),
        defaults: HashMap::new(),
        policies: HashMap::new(),
        outgoing,
        incoming,
        between,
        ..Default::default()
    }
}

fn row(col: &str, val: Value) -> HashMap<String, Value> {
    HashMap::from([(col.to_owned(), val)])
}

// ===========================================================================
// Test 1: auto_migrate_rename_workflow
// ===========================================================================

#[test]
fn auto_migrate_rename_workflow() {
    // Schema v1: root -> root.text (string)
    let v1 = build_schema(
        &[("root", "object"), ("root.text", "string")],
        &[("root", "root.text", "prop", "text")],
    );

    // Schema v2: root -> root.body (string), field renamed
    let v2 = build_schema(
        &[("root", "object"), ("root.body", "string")],
        &[("root", "root.body", "prop", "body")],
    );

    // Use find_best_morphism to discover the mapping
    let opts = SearchOptions::default();
    let best = find_best_morphism(&v1, &v2, &opts).expect("the network poses");
    assert!(best.is_some(), "should find a morphism for rename");

    let morphism = best.unwrap();
    // root -> root (identity)
    assert_eq!(
        morphism.vertex_map.get("root").map(Name::as_str),
        Some("root"),
    );
    // root.text -> root.body (renamed)
    assert_eq!(
        morphism.vertex_map.get("root.text").map(Name::as_str),
        Some("root.body"),
    );
    // All source vertices are mapped (no delete+add)
    assert_eq!(morphism.vertex_map.len(), 2);

    // Convert to migration and verify it maps the edge too
    let mig = morphism_to_migration(&morphism);
    assert_eq!(mig.vertex_map.len(), 2);
    assert!(!mig.edge_map.is_empty(), "edge should be mapped");

    // Verify through a VCS repo workflow
    let dir = tempfile::tempdir().unwrap();
    let mut repo = Repository::init(dir.path()).unwrap();
    repo.add(&v1).unwrap();
    repo.commit("initial", "alice").unwrap();

    // Stage v2; the auto migration should handle the rename
    let index = repo.add(&v2).unwrap();
    assert!(
        index.staged.is_some(),
        "v2 should be staged with auto-derived migration"
    );
    let staged = index.staged.unwrap();
    assert!(
        staged.migration_id.is_some(),
        "auto-derived migration should exist"
    );
}

// ===========================================================================
// Test 2: discover_overlap_and_pushout_integration
// ===========================================================================

#[test]
fn discover_overlap_and_pushout_integration() {
    // Protocol A: person -> person.name (string)
    let schema_a = build_schema(
        &[("person", "object"), ("person.name", "string")],
        &[("person", "person.name", "prop", "name")],
    );

    // Protocol B: user -> user.name (string), user.age (integer)
    let schema_b = build_schema(
        &[
            ("user", "object"),
            ("user.name", "string"),
            ("user.age", "integer"),
        ],
        &[
            ("user", "user.name", "prop", "name"),
            ("user", "user.age", "prop", "age"),
        ],
    );

    // Discover the shared structure: both have object -> string with "name" edge
    let overlap = discover_overlap(&schema_a, &schema_b, &test_protocol()).unwrap();

    // Should find at least the object+string subgraph
    assert!(
        overlap.vertex_pairs.len() >= 2,
        "should find at least 2 overlapping vertices, got {}",
        overlap.vertex_pairs.len()
    );
    assert!(
        !overlap.edge_pairs.is_empty(),
        "should find at least 1 overlapping edge"
    );

    // Compute the pushout
    let (pushout, left_m, right_m) = schema_pushout(&schema_a, &schema_b, &overlap).unwrap();

    // Pushout should have all vertices from both schemas, minus merged ones
    let expected_verts =
        schema_a.vertex_count() + schema_b.vertex_count() - overlap.vertex_pairs.len();
    assert_eq!(
        pushout.vertex_count(),
        expected_verts,
        "pushout should have correct vertex count"
    );

    // Both morphisms should map all source vertices to the pushout
    assert_eq!(
        left_m.vertex_map.len(),
        schema_a.vertex_count(),
        "left morphism should cover all left vertices"
    );
    assert_eq!(
        right_m.vertex_map.len(),
        schema_b.vertex_count(),
        "right morphism should cover all right vertices"
    );

    // All morphism targets should exist in the pushout
    for tgt in left_m.vertex_map.values() {
        assert!(
            pushout.has_vertex(tgt),
            "left morphism target {tgt} should be in pushout"
        );
    }
    for tgt in right_m.vertex_map.values() {
        assert!(
            pushout.has_vertex(tgt),
            "right morphism target {tgt} should be in pushout"
        );
    }
}

// ===========================================================================
// Test 3: sigma_then_chase_workflow
// ===========================================================================

#[test]
fn sigma_then_chase_workflow() {
    // Source schema: user (object)
    // Target schema: user (object) -> profile (string) [required]
    let profile_edge = make_edge("user", "profile", "prop", "profile");

    let src_schema = bare_schema(&[("user", "object")], &[], HashMap::new());

    let required = HashMap::from([(Name::from("user"), vec![profile_edge.clone()])]);
    let tgt_schema = bare_schema(
        &[("user", "object"), ("profile", "string")],
        std::slice::from_ref(&profile_edge),
        required,
    );

    // Create a functor instance with one user row
    let instance = FInstance::new()
        .with_table("user", vec![HashMap::new()])
        .unwrap();

    // Build migration: user -> user (identity), no edge mapping yet
    let mig = Migration {
        vertex_map: HashMap::from([("user".into(), "user".into())]),
        edge_map: HashMap::new(),
        hyper_edge_map: HashMap::new(),
        label_map: HashMap::new(),
        resolver: HashMap::new(),
        hyper_resolver: HashMap::new(),
        expr_resolvers: HashMap::new(),
        coercions: HashMap::new(),
        domain: None,
        codomain: None,
        severed: std::collections::BTreeSet::new(),
    };

    // Compile and apply Sigma_F (extend)
    let compiled = compile(&src_schema, &tgt_schema, &mig).unwrap();
    let protocol = test_protocol();
    let extended = panproto_inst::functor_extend_engine(
        &instance,
        &src_schema,
        &tgt_schema,
        &compiled,
        BoundaryProtocols {
            src: &protocol,
            tgt: &protocol,
        },
    )
    .unwrap();

    // After extend, "user" table should have 1 row, "profile" should be empty
    assert_eq!(extended.row_count("user"), 1);
    assert_eq!(extended.row_count("profile"), 0);

    // Extract dependencies from target schema
    let deps = dependencies_from_schema(&tgt_schema);
    assert!(
        !deps.is_empty(),
        "required edge should produce a dependency"
    );

    // Run chase to add missing profile rows
    let chased = saturate_row_existence(&extended, &deps, 10).unwrap();
    assert!(
        chased.row_count("profile") >= 1,
        "chase should add a profile row for the existing user"
    );
}

// ===========================================================================
// Test 4: pi_functor_product_workflow
// ===========================================================================

/// The attribute arrow `src -prop(column)-> src.column`.
fn prop(src: &str, column: &str) -> Edge {
    Edge {
        src: src.into(),
        tgt: format!("{src}.{column}").into(),
        kind: "prop".into(),
        name: Some(column.into()),
    }
}

/// Tables of kind `table`, each with `integer` columns reached by `prop`
/// edges.
fn column_schema(tables: &[(&str, &[&str])]) -> Schema {
    let mut vertices = HashMap::new();
    let mut edges = HashMap::new();
    for (table, columns) in tables {
        vertices.insert(
            Name::from(*table),
            Vertex {
                id: (*table).into(),
                kind: "table".into(),
                nsid: None,
            },
        );
        for column in *columns {
            let edge = prop(table, column);
            vertices.insert(
                edge.tgt.clone(),
                Vertex {
                    id: edge.tgt.clone(),
                    kind: "integer".into(),
                    nsid: None,
                },
            );
            edges.insert(edge, Name::from("prop"));
        }
    }
    Schema {
        vertices,
        edges,
        ..Schema::default()
    }
}

#[test]
fn pi_functor_product_workflow() {
    // Two source tables map to the same target table, each carrying its own
    // column there. Pi takes the limit over the fibre: the two tables share
    // no target column, so every pair of one row of each is a cone, and each
    // limit row holds the cells of both.
    let src_schema = column_schema(&[("table_a", &["x"]), ("table_b", &["y"])]);
    let tgt_schema = column_schema(&[("merged", &["x", "y"])]);
    let protocol = Protocol {
        value_kinds: std::collections::BTreeMap::from([(
            "integer".to_owned(),
            panproto_schema::ScalarKind::Int {
                bits: 64,
                signed: true,
            },
        )]),
        non_value_kinds: std::collections::BTreeSet::from(["table".to_owned()]),
        ..test_protocol()
    };

    let compiled = panproto_inst::CompiledMigration {
        vertex_remap: HashMap::from([
            (Name::from("table_a"), Name::from("merged")),
            (Name::from("table_b"), Name::from("merged")),
            (Name::from("table_a.x"), Name::from("merged.x")),
            (Name::from("table_b.y"), Name::from("merged.y")),
        ]),
        edge_remap: HashMap::from([
            (prop("table_a", "x"), prop("merged", "x")),
            (prop("table_b", "y"), prop("merged", "y")),
        ]),
        ..panproto_inst::CompiledMigration::default()
    };

    let instance = FInstance::new()
        .with_table(
            "table_a",
            vec![row("x", Value::Int(1)), row("x", Value::Int(2))],
        )
        .and_then(|f| {
            f.with_table(
                "table_b",
                vec![
                    row("y", Value::Int(10)),
                    row("y", Value::Int(20)),
                    row("y", Value::Int(30)),
                ],
            )
        })
        .unwrap();

    let result = panproto_inst::functor_pi(
        &instance,
        &src_schema,
        &protocol,
        &tgt_schema,
        &protocol,
        &compiled,
        1000,
    )
    .unwrap();

    assert_eq!(result.row_count("merged"), 6);
    let mut pairs = Vec::new();
    for (_, cells) in result.rows("merged") {
        let mut columns: Vec<&String> = cells.keys().collect();
        columns.sort();
        assert_eq!(
            columns,
            ["x", "y"],
            "each row has exactly the cells x and y"
        );
        match (&cells["x"], &cells["y"]) {
            (Value::Int(x), Value::Int(y)) => pairs.push((*x, *y)),
            other => panic!("integer cells, not {other:?}"),
        }
    }
    pairs.sort_unstable();
    assert_eq!(
        pairs,
        [(1, 10), (1, 20), (1, 30), (2, 10), (2, 20), (2, 30)],
        "the six pairs of one row of each table"
    );
}

// ===========================================================================
// Test 5: rename_detect_in_vcs_context
// ===========================================================================

#[test]
fn rename_detect_in_vcs_context() {
    // v1: root -> root.firstName (string), root -> root.lastName (string)
    let v1 = build_schema(
        &[
            ("root", "object"),
            ("root.firstName", "string"),
            ("root.lastName", "string"),
        ],
        &[
            ("root", "root.firstName", "prop", "firstName"),
            ("root", "root.lastName", "prop", "lastName"),
        ],
    );

    // v2: root -> root.givenName (string), root -> root.familyName (string)
    let v2 = build_schema(
        &[
            ("root", "object"),
            ("root.givenName", "string"),
            ("root.familyName", "string"),
        ],
        &[
            ("root", "root.givenName", "prop", "givenName"),
            ("root", "root.familyName", "prop", "familyName"),
        ],
    );

    // Detect vertex renames
    let vertex_renames = rename_detect::detect_vertex_renames(&v1, &v2, 0.3);
    assert_eq!(vertex_renames.len(), 2, "should detect 2 vertex renames");

    // Collect renamed pairs for easier assertion
    let rename_pairs: HashMap<&str, &str> = vertex_renames
        .iter()
        .map(|r| (r.rename.old.as_ref(), r.rename.new.as_ref()))
        .collect();

    assert!(
        rename_pairs.contains_key("root.firstName"),
        "should detect firstName rename"
    );
    assert!(
        rename_pairs.contains_key("root.lastName"),
        "should detect lastName rename"
    );

    // Detect edge renames
    let edge_renames = rename_detect::detect_edge_renames(&v1, &v2, 0.3);
    // Edge renames should detect firstName -> givenName and lastName -> familyName
    // These have moderate edit distance so they may or may not pass the threshold
    // depending on the scoring. Check that at least some are detected.
    // (The edge rename depends on the surviving vertex pairs, so the edge
    //  between root and the renamed vertex is removed+added, not renamed.
    //  Edge renames only apply between surviving vertex pairs.)
    // Since root survives but firstName/lastName do not, edge renames
    // won't fire here; that is correct behavior.
    let _ = edge_renames;

    // Now test with an edge-only rename scenario: same vertices, different edge labels
    let v3 = build_schema(
        &[("root", "object"), ("root.x", "string")],
        &[("root", "root.x", "prop", "label")],
    );

    let proto = test_protocol();
    let v4 = SchemaBuilder::new(&proto)
        .vertex("root", "object", None::<&str>)
        .unwrap()
        .vertex("root.x", "string", None::<&str>)
        .unwrap()
        .edge("root", "root.x", "prop", Some("labels"))
        .unwrap()
        .build()
        .unwrap();

    let edge_renames_2 = rename_detect::detect_edge_renames(&v3, &v4, 0.3);
    assert!(
        !edge_renames_2.is_empty(),
        "should detect edge rename: label -> labels"
    );
    assert_eq!(edge_renames_2[0].rename.old.as_ref(), "label");
    assert_eq!(edge_renames_2[0].rename.new.as_ref(), "labels");
}

// ===========================================================================
// Test 6: full_pipeline_auto_morphism_to_lift
// ===========================================================================

#[test]
fn full_pipeline_auto_morphism_to_lift() {
    // Old schema: root -> root.text (string)
    let old_edge = make_edge("root", "root.text", "prop", "text");
    let old_schema = bare_schema(
        &[("root", "object"), ("root.text", "string")],
        std::slice::from_ref(&old_edge),
        HashMap::new(),
    );

    // New schema: root -> root.body (string), renamed field
    let new_edge = make_edge("root", "root.body", "prop", "body");
    let new_schema = bare_schema(
        &[("root", "object"), ("root.body", "string")],
        std::slice::from_ref(&new_edge),
        HashMap::new(),
    );

    // Create a W-type instance of the old schema
    let mut nodes = HashMap::new();
    nodes.insert(0, Node::new(0, "root"));
    nodes.insert(1, Node::new(1, "root.text"));
    let arcs = vec![(0, 1, old_edge)];
    let instance = WInstance::new(nodes, arcs, vec![], 0, Name::from("root"));

    // Discover the migration automatically
    let opts = SearchOptions::default();
    let best = find_best_morphism(&old_schema, &new_schema, &opts)
        .expect("the network poses")
        .unwrap();
    let mig = morphism_to_migration(&best);

    // Verify the morphism maps correctly
    assert_eq!(mig.vertex_map.get("root").map(Name::as_str), Some("root"));
    assert_eq!(
        mig.vertex_map.get("root.text").map(Name::as_str),
        Some("root.body")
    );

    // Compile the migration
    let compiled = compile(&old_schema, &new_schema, &mig).unwrap();

    // Lift via Sigma_F (left Kan extension) since we have renames
    let protocol = test_protocol();
    let lifted = lift_wtype_sigma(
        &compiled,
        &old_schema,
        &new_schema,
        &instance,
        panproto_inst::BoundaryProtocols {
            src: &protocol,
            tgt: &protocol,
        },
    )
    .unwrap();

    // Verify lifted instance structure
    assert_eq!(lifted.node_count(), 2, "should preserve both nodes");
    assert_eq!(lifted.arc_count(), 1, "should preserve the arc");

    // Verify anchors were remapped
    let root_node = lifted.nodes.get(&0).unwrap();
    assert_eq!(root_node.anchor.as_str(), "root");

    let leaf_node = lifted.nodes.get(&1).unwrap();
    assert_eq!(
        leaf_node.anchor.as_str(),
        "root.body",
        "leaf anchor should be remapped to root.body"
    );
}

// ===========================================================================
// Test 7: schema_pushout_with_overlap_and_lift
// ===========================================================================

#[test]
fn schema_pushout_with_overlap_and_lift() {
    // Schema A: root -> root.name (string), root -> root.email (string)
    let schema_a = build_schema(
        &[
            ("root", "object"),
            ("root.name", "string"),
            ("root.email", "string"),
        ],
        &[
            ("root", "root.name", "prop", "name"),
            ("root", "root.email", "prop", "email"),
        ],
    );

    // Schema B: base -> base.name (string), base -> base.phone (string)
    let schema_b = build_schema(
        &[
            ("base", "object"),
            ("base.name", "string"),
            ("base.phone", "string"),
        ],
        &[
            ("base", "base.name", "prop", "name"),
            ("base", "base.phone", "prop", "phone"),
        ],
    );

    // Discover overlap: both have object + string with "name" edge
    let overlap = discover_overlap(&schema_a, &schema_b, &test_protocol()).unwrap();
    assert!(
        overlap.vertex_pairs.len() >= 2,
        "should find overlapping object+string vertices"
    );

    // Compute pushout
    let (pushout, left_m, right_m) = schema_pushout(&schema_a, &schema_b, &overlap).unwrap();

    // The pushout should contain all unique vertices
    // A has: root, root.name, root.email (3)
    // B has: base, base.name, base.phone (3)
    // Overlap merges at least 2, so pushout has at most 4 vertices
    assert!(
        pushout.vertex_count() <= 4,
        "pushout should merge overlapping vertices, got {}",
        pushout.vertex_count()
    );
    assert!(
        pushout.vertex_count() >= 3,
        "pushout should have at least 3 vertices (root + name + email/phone), got {}",
        pushout.vertex_count()
    );

    // Validate morphism targets are in pushout
    for (src_v, tgt_v) in &left_m.vertex_map {
        assert!(
            pushout.has_vertex(tgt_v),
            "left morphism target {tgt_v} (from {src_v}) should be in pushout"
        );
    }
    for (src_v, tgt_v) in &right_m.vertex_map {
        assert!(
            pushout.has_vertex(tgt_v),
            "right morphism target {tgt_v} (from {src_v}) should be in pushout"
        );
    }

    // Lift an instance from schema A into the pushout using the left morphism
    let left_mig = Migration {
        vertex_map: left_m.vertex_map,
        edge_map: left_m.edge_map,
        hyper_edge_map: HashMap::new(),
        label_map: HashMap::new(),
        resolver: HashMap::new(),
        hyper_resolver: HashMap::new(),
        expr_resolvers: HashMap::new(),
        coercions: HashMap::new(),
        domain: None,
        codomain: None,
        severed: std::collections::BTreeSet::new(),
    };

    let compiled = compile(&schema_a, &pushout, &left_mig).unwrap();

    // Create a W-type instance for schema A
    let name_edge = make_edge("root", "root.name", "prop", "name");
    let email_edge = make_edge("root", "root.email", "prop", "email");

    let mut nodes = HashMap::new();
    nodes.insert(0, Node::new(0, "root"));
    nodes.insert(1, Node::new(1, "root.name"));
    nodes.insert(2, Node::new(2, "root.email"));
    let arcs = vec![(0, 1, name_edge), (0, 2, email_edge)];
    let instance = WInstance::new(nodes, arcs, vec![], 0, Name::from("root"));

    // Lift the instance into the pushout schema
    let protocol = test_protocol();
    let lifted = lift_wtype(
        &compiled,
        &schema_a,
        &pushout,
        &instance,
        panproto_inst::BoundaryProtocols {
            src: &protocol,
            tgt: &protocol,
        },
    )
    .unwrap();

    // Verify the lifted instance has the same node count (all vertices survive)
    assert_eq!(
        lifted.node_count(),
        3,
        "all 3 nodes should survive in pushout"
    );

    // Verify anchors match pushout vertex IDs
    for node in lifted.nodes.values() {
        assert!(
            pushout.has_vertex(&node.anchor),
            "lifted node anchor {} should exist in pushout",
            node.anchor
        );
    }
}

// ===========================================================================
// Test 7: auto-derived migrations never contract
// ===========================================================================

/// Is every source vertex sent to a distinct target?
fn vertex_map_is_injective(mig: &Migration) -> bool {
    let mut seen = HashSet::new();
    mig.vertex_map
        .values()
        .all(|target| seen.insert(target.clone()))
}

/// Fixtures whose diffs invite the span search to contract.
///
/// Each is `(label, old, new)`. Every one pairs a rename the diff reads as a
/// removal plus an addition with removals that have no counterpart, which is
/// the shape that scores a contraction above the honest partial map when the
/// search ranks candidates by coverage alone.
fn contraction_bait() -> Vec<(&'static str, Schema, Schema)> {
    vec![
        (
            // Rename one field, drop its three siblings. The contraction sends
            // all four onto the renamed field.
            "rename one, drop three",
            build_schema(
                &[
                    ("root", "object"),
                    ("a", "string"),
                    ("b", "string"),
                    ("c", "string"),
                    ("d", "string"),
                ],
                &[
                    ("root", "a", "prop", "a"),
                    ("root", "b", "prop", "b"),
                    ("root", "c", "prop", "c"),
                    ("root", "d", "prop", "d"),
                ],
            ),
            build_schema(
                &[("root", "object"), ("keep", "string")],
                &[("root", "keep", "prop", "a")],
            ),
        ),
        (
            // Five integer fields retyped to string, with one integer field
            // added. Only the added field is kind-compatible with the five, so
            // the sole total morphism sends all five onto it.
            "retype five, add one of the old kind",
            build_schema(
                &[
                    ("root", "object"),
                    ("i1", "integer"),
                    ("i2", "integer"),
                    ("i3", "integer"),
                    ("i4", "integer"),
                    ("i5", "integer"),
                ],
                &[
                    ("root", "i1", "prop", "fk"),
                    ("root", "i2", "prop", "fk"),
                    ("root", "i3", "prop", "fk"),
                    ("root", "i4", "prop", "fk"),
                    ("root", "i5", "prop", "fk"),
                ],
            ),
            build_schema(
                &[
                    ("root", "object"),
                    ("s1", "string"),
                    ("s2", "string"),
                    ("s3", "string"),
                    ("s4", "string"),
                    ("s5", "string"),
                    ("z", "integer"),
                ],
                &[
                    ("root", "s1", "prop", "fk"),
                    ("root", "s2", "prop", "fk"),
                    ("root", "s3", "prop", "fk"),
                    ("root", "s4", "prop", "fk"),
                    ("root", "s5", "prop", "fk"),
                    ("root", "z", "prop", "z"),
                ],
            ),
        ),
        (
            // A pure deletion: four of five fields go away and nothing is
            // added. The contraction sends the four onto the survivor.
            "drop four of five fields",
            build_schema(
                &[
                    ("root", "object"),
                    ("root.a", "string"),
                    ("root.b", "string"),
                    ("root.c", "string"),
                    ("root.d", "string"),
                    ("root.e", "string"),
                ],
                &[
                    ("root", "root.a", "prop", "a"),
                    ("root", "root.b", "prop", "b"),
                    ("root", "root.c", "prop", "c"),
                    ("root", "root.d", "prop", "d"),
                    ("root", "root.e", "prop", "e"),
                ],
            ),
            build_schema(
                &[("root", "object"), ("root.a", "string")],
                &[("root", "root.a", "prop", "a")],
            ),
        ),
    ]
}

/// An auto-derived migration is injective on vertices.
///
/// Auto-derivation leaves `resolver` empty and directs the user to an explicit
/// migration file when contraction resolution is needed, so a derived map that
/// sends two old vertices to one new vertex is an unresolved contraction. Under
/// `Pi` it is rejected as a non-injective vertex map; under `Sigma` it silently
/// reproduces each contracted vertex's data under the shared target.
#[test]
fn auto_derived_migration_never_contracts() {
    for (label, old, new) in contraction_bait() {
        let d = panproto_check::diff::diff(&old, &new);
        let mig = panproto_vcs::auto_mig::derive_migration(&old, &new, &d);

        let mut pairs: Vec<(String, String)> = mig
            .vertex_map
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pairs.sort();
        assert!(
            vertex_map_is_injective(&mig),
            "{label}: auto-derived migration contracts: {pairs:?}"
        );
    }
}

/// The contraction is what a total-morphism search offers on these pairs.
///
/// This is the fact that makes the previous test load-bearing rather than
/// vacuous. On every fixture a total morphism exists, it covers every old
/// vertex, it covers strictly more than the derived migration does, and it is a
/// contraction. So a coverage-ranked second pass over `find_best_morphism`
/// would find a candidate, clear a "derived map covers less than half" gate,
/// pass `check_morphism`, and adopt the contraction. Staging runs no such pass:
/// it takes `derive_migration` and stops.
#[test]
fn the_total_morphism_these_pairs_admit_is_a_contraction() {
    for (label, old, new) in contraction_bait() {
        let d = panproto_check::diff::diff(&old, &new);
        let mig = panproto_vcs::auto_mig::derive_migration(&old, &new, &d);

        let best = find_best_morphism(&old, &new, &SearchOptions::default())
            .expect("the network poses")
            .unwrap_or_else(|| panic!("{label}: expected a total morphism"));
        assert_eq!(
            best.vertex_map.len(),
            old.vertex_count(),
            "{label}: a total morphism covers every old vertex"
        );
        assert!(
            best.vertex_map.len() > mig.vertex_map.len(),
            "{label}: the total morphism must cover more than the derived map, \
             or a coverage-ranked pass could not prefer it"
        );
        assert!(
            mig.vertex_map.len() * 2 < old.vertex_count(),
            "{label}: the derived map must fall under half, or the gate a \
             second pass sits behind never opens"
        );

        let mut spliced = morphism_to_migration(&best);
        spliced.hyper_edge_map.clone_from(&mig.hyper_edge_map);
        spliced.label_map.clone_from(&mig.label_map);
        assert!(
            !vertex_map_is_injective(&spliced),
            "{label}: the total morphism must be a contraction, or adopting it \
             would be harmless and this fixture proves nothing"
        );

        let (dom, cod, morph) = panproto_mig::induced_theory_morphism(&old, &new, &spliced);
        assert!(
            panproto_gat::check_morphism(&morph, &dom, &cod).is_ok(),
            "{label}: the contraction type-checks, so `check_morphism` is not \
             what keeps it out of the stored migration"
        );
    }
}

/// The migration a commit stores is injective on vertices.
///
/// Same claim as `auto_derived_migration_never_contracts`, made of the object
/// the repository actually writes rather than of the derivation in isolation,
/// so that a recovery pass added between `derive_migration` and the store
/// cannot reintroduce the contraction unnoticed.
#[test]
fn committed_migration_never_contracts() {
    for (label, old, new) in contraction_bait() {
        let dir = tempfile::tempdir().unwrap();
        let mut repo = Repository::init(dir.path()).unwrap();
        repo.add(&old).unwrap();
        repo.commit("old", "alice").unwrap();
        repo.add(&new).unwrap();
        let commit_id = repo.commit("new", "alice").unwrap();

        let commit = match repo.store().get(&commit_id).unwrap() {
            panproto_vcs::object::Object::Commit(c) => c,
            other => panic!("{label}: expected Commit, got {}", other.type_name()),
        };
        let mig_id = commit
            .migration_id
            .unwrap_or_else(|| panic!("{label}: the second commit stores a migration"));
        let stored = match repo.store().get(&mig_id).unwrap() {
            panproto_vcs::object::Object::Migration { mapping, .. } => mapping,
            other => panic!("{label}: expected Migration, got {}", other.type_name()),
        };

        let mut pairs: Vec<(String, String)> = stored
            .vertex_map
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        pairs.sort();
        assert!(
            vertex_map_is_injective(&stored),
            "{label}: the stored migration contracts: {pairs:?}"
        );
        assert!(
            stored.resolver.is_empty(),
            "{label}: auto-derivation supplies no contraction resolver, which \
             is why the map above has to be injective"
        );
    }
}

// ---------------------------------------------------------------------------
// What an auto-derived migration may not do
// ---------------------------------------------------------------------------

/// A protocol with a `record` kind, for the rename-detection fixtures.
fn record_protocol() -> Protocol {
    Protocol {
        name: "test".into(),
        schema_theory: "ThTest".into(),
        instance_theory: "ThWType".into(),
        edge_rules: vec![],
        obj_kinds: vec!["record".into(), "string".into(), "integer".into()],
        constraint_sorts: vec![],
        ..Default::default()
    }
}

fn build_with(
    proto: &Protocol,
    vertices: &[(&str, &str)],
    edges: &[(&str, &str, &str, &str)],
) -> Schema {
    let mut builder = SchemaBuilder::new(proto);
    for (id, kind) in vertices {
        builder = builder.vertex(id, kind, None::<&str>).unwrap();
    }
    for (src, tgt, kind, name) in edges {
        builder = builder.edge(src, tgt, kind, Some(*name)).unwrap();
    }
    builder.build().unwrap()
}

/// A detected rename that disagrees on kind must not be pinned.
///
/// `detect_vertex_renames` scores 0.2 for matching incoming edge labels plus
/// 0.2 for a short edit distance and never requires kind agreement, so
/// `post.count: integer` and `post.counter: string` come back at 0.40. Pinned,
/// `domain_of` keeps a pinned target only when the kinds match, so the vertex
/// is left with `⊥` alone and the search drops it — even though
/// `post.total: integer` was there to take it.
#[test]
fn a_kind_incompatible_rename_is_not_pinned() {
    let proto = record_protocol();
    let old = build_with(
        &proto,
        &[
            ("post", "record"),
            ("post.count", "integer"),
            ("post.tag", "string"),
        ],
        &[
            ("post", "post.count", "prop", "count"),
            ("post", "post.tag", "prop", "tag"),
        ],
    );
    let new = build_with(
        &proto,
        &[
            ("post", "record"),
            ("post.counter", "string"),
            ("post.total", "integer"),
        ],
        &[
            ("post", "post.counter", "prop", "count"),
            ("post", "post.total", "prop", "total"),
        ],
    );

    // The premise: the detector really does propose the kind-crossing rename.
    let detected = rename_detect::detect_vertex_renames(&old, &new, 0.3);
    assert!(
        detected
            .iter()
            .any(|d| d.rename.old.as_ref() == "post.count"
                && d.rename.new.as_ref() == "post.counter"),
        "the fixture depends on this detection: {detected:?}"
    );

    let diff = panproto_check::diff::diff(&old, &new);
    let migration = panproto_vcs::auto_mig::derive_migration(&old, &new, &diff);
    assert!(
        migration.vertex_map.contains_key("post.count"),
        "an integer field with an integer counterpart was dropped by a \
         kind-crossing pin: {:?}",
        migration.vertex_map
    );
}

/// An auto-derived migration's edge map must be injective.
///
/// `monic` is injectivity on vertices only, so the right leg of a monic span
/// may still send two parallel source edges to one target edge. A stored
/// migration that contracts on edges says two fields become one without saying
/// how, and the lift then delivers both values under one name.
#[test]
fn an_auto_derived_migration_never_contracts_on_edges() {
    let proto = record_protocol();
    // Two parallel props between the same vertex pair on the old side, one on
    // the new side, plus a vertex rename so the enhancement path is reached.
    let old = build_with(
        &proto,
        &[("root", "record"), ("leaf", "string")],
        &[("root", "leaf", "prop", "a"), ("root", "leaf", "prop", "b")],
    );
    let new = build_with(
        &proto,
        &[("root", "record"), ("leaf2", "string")],
        &[("root", "leaf2", "prop", "a")],
    );

    let diff = panproto_check::diff::diff(&old, &new);
    let migration = panproto_vcs::auto_mig::derive_migration(&old, &new, &diff);

    let mut images: Vec<&Edge> = migration.edge_map.values().collect();
    let before = images.len();
    images.sort_unstable();
    images.dedup();
    assert_eq!(
        images.len(),
        before,
        "two source edges share one image: {:?}",
        migration.edge_map
    );
}

/// A three-way merge must keep a vertex's NSID and the `nsids` map in step.
///
/// `merge_vertices` branches on kind changes and never looks at the NSID, while
/// `merge_nsids` merges the map, so a side that adds an NSID to a vertex it
/// does not otherwise touch lands in the map alone. The two copies of one fact
/// then disagree, and the disagreement is baked into the commit's content
/// address.
#[test]
fn a_three_way_merge_keeps_both_copies_of_an_nsid_in_step() {
    let proto = test_protocol();
    let base = SchemaBuilder::new(&proto)
        .vertex("root", "object", None::<&str>)
        .unwrap()
        .build()
        .unwrap();
    let ours = base.clone();
    let theirs = SchemaBuilder::new(&proto)
        .vertex("root", "object", Some("com.example.root"))
        .unwrap()
        .build()
        .unwrap();

    let merged = panproto_vcs::merge::three_way_merge(&base, &ours, &theirs);
    assert_eq!(
        merged.merged_schema.vertices["root"].nsid.as_ref(),
        merged.merged_schema.nsids.get("root"),
        "the vertex's copy of the NSID and the map's copy must agree"
    );
}
