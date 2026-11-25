#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Release-scope differentials for restrict and contraction.
//!
//! The optimized production algorithms are compared with the deliberately
//! small, ordered reference carrier. The contraction region is checked a
//! second time by explicit walk enumeration, so agreement between two graph
//! searches is not accepted as its own proof.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use panproto_expr::{BuiltinOp, Expr, Literal};
use panproto_inst::{
    BoundaryProtocols, CellFate, CompiledMigration, ContractionPlan, EdgeFate, EdgeId, EdgeImage,
    ElementOps, FInstance, Fan, FieldPresence, GEdge, GInstance, GraphComplement, IdFloor, Node,
    NodeShape, PairResolution, RestrictError, RestrictPlan, RowId, SynthKey, UnresolvedReason,
    Value, WInstance, collect_scalar_child_values, functor_restrict_with_plan,
    graph_restrict_with_plan, resolve_pair, wtype_restrict_with_plan,
};
use panproto_reference::enumerate::restrict_and_contraction::{
    ChildBindingSlot, ColumnState, ExpansionState, PairResolutionCase, PairState, TreeFloorCase,
    TreeRestrictCase, TreeRoute, child_binding_cases, column_fate_cases, pair_resolution_cases,
    release_graphs, release_schemas, severed_migrations, survival_classifications,
    tree_restrict_cases, trees,
};
use panproto_reference::lens::{
    GraphLens as RefGraphLens, tree_component_view, tree_get as reference_tree_get,
};
use panproto_reference::migration::Migration as RefMigration;
use panproto_reference::model::{
    Fan as RefFan, GEdge as RefGEdge, Graph as RefGraph, Node as RefNode,
    NodeShape as RefNodeShape, SEdge as RefEdge, Tree as RefTree,
};
use panproto_reference::restrict::{
    self, ColumnFate as RefColumnFate, Complement as RefComplement, EdgeFate as RefEdgeFate,
    EngineError as RefEngineError, NoValueLayer, PairResolution as RefPairResolution,
    PlanError as RefPlanError, RestrictError as RefRestrictError, SynthKey as RefSynthKey,
    UnresolvedReason as RefUnresolvedReason,
};
use panproto_reference::schema::{HyperEdge as RefHyperEdge, Schema as RefSchema};
use panproto_reference::value::{Presence as RefPresence, Value as RefValue};
use panproto_schema::{Edge, Protocol, ScalarKind, Schema, SchemaBuilder};

fn prod_edge(edge: &RefEdge) -> Edge {
    Edge {
        src: edge.src.as_str().into(),
        tgt: edge.tgt.as_str().into(),
        kind: edge.kind.as_str().into(),
        name: edge.name.as_deref().map(Into::into),
    }
}

fn ref_edge(edge: &Edge) -> RefEdge {
    RefEdge::new(&edge.src, &edge.tgt, &edge.kind, edge.name.as_deref())
}

fn prod_schema(schema: &RefSchema) -> Schema {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol);
    for (vertex, kind) in &schema.vertices {
        builder = builder
            .vertex(vertex, kind, None)
            .expect("reference vertex");
    }
    for edge in &schema.edges {
        builder = builder
            .edge(&edge.src, &edge.tgt, &edge.kind, edge.name.as_deref())
            .expect("reference edge");
    }
    for (id, hyper) in &schema.hyper_edges {
        builder = builder
            .hyper_edge(
                id,
                &hyper.kind,
                hyper
                    .signature
                    .iter()
                    .map(|(label, vertex)| (label.clone(), vertex.clone()))
                    .collect(),
                &hyper.parent_label,
            )
            .expect("reference hyper-edge");
    }
    builder.build().expect("reference schema")
}

fn prod_migration(migration: &RefMigration) -> CompiledMigration {
    let mut out = CompiledMigration {
        surviving_verts: migration
            .surviving_verts
            .iter()
            .map(|vertex| vertex.as_str().into())
            .collect(),
        surviving_edges: migration.surviving_edges.iter().map(prod_edge).collect(),
        vertex_remap: migration
            .vertex_remap
            .iter()
            .map(|(source, target)| (source.as_str().into(), target.as_str().into()))
            .collect(),
        edge_remap: migration
            .edge_remap
            .iter()
            .map(|(source, target)| (prod_edge(source), prod_edge(target)))
            .collect(),
        resolver: migration
            .resolver
            .iter()
            .map(|((source, target), edge)| {
                (
                    (source.as_str().into(), target.as_str().into()),
                    prod_edge(edge),
                )
            })
            .collect(),
        expansion_path: migration
            .expansion_path
            .iter()
            .map(|((source, target), path)| {
                (
                    (source.as_str().into(), target.as_str().into()),
                    path.iter().map(|anchor| anchor.as_str().into()).collect(),
                )
            })
            .collect(),
        severed: migration.severed.iter().map(prod_edge).collect(),
        ..CompiledMigration::default()
    };
    for vertex in &migration.conditional {
        out.conditional_survival
            .insert(vertex.as_str().into(), Expr::Lit(Literal::Bool(true)));
    }
    assert!(
        migration.hyper_resolver.is_empty() && migration.transformed.is_empty(),
        "release structural scope has no fan or value program"
    );
    out
}

fn edge_text(edge: &RefEdge) -> String {
    format!("{}>{}:{}:{:?}", edge.src, edge.tgt, edge.kind, edge.name)
}

fn ref_reason(reason: &RefUnresolvedReason) -> String {
    match reason {
        RefUnresolvedReason::NoEdge => "none".to_owned(),
        RefUnresolvedReason::Ambiguous { count } => format!("ambiguous:{count}"),
    }
}

fn prod_reason(reason: &UnresolvedReason) -> String {
    match reason {
        UnresolvedReason::NoEdge => "none".to_owned(),
        UnresolvedReason::Ambiguous { count } => format!("ambiguous:{count}"),
    }
}

fn ref_fate(fate: &RefEdgeFate) -> String {
    match fate {
        RefEdgeFate::Keep(edge) => format!("keep:{}", edge_text(edge)),
        RefEdgeFate::Expand {
            intermediates,
            labels,
        } => format!(
            "expand:{intermediates:?}:{}",
            labels.iter().map(edge_text).collect::<Vec<_>>().join("|")
        ),
        RefEdgeFate::Drop => "drop".to_owned(),
        RefEdgeFate::Unresolved(source, target, reason) => {
            format!("unresolved:{source}>{target}:{}", ref_reason(reason))
        }
    }
}

fn ref_fate_without_hop(fate: &RefEdgeFate) -> String {
    match fate {
        RefEdgeFate::Unresolved(_, _, reason) => {
            format!("unresolved:*:*:{}", ref_reason(reason))
        }
        other => ref_fate(other),
    }
}

fn prod_fate(fate: &EdgeFate) -> String {
    match fate {
        EdgeFate::Keep(edge) => format!("keep:{}", edge_text(&ref_edge(edge))),
        EdgeFate::Expand {
            intermediates,
            labels,
        } => format!(
            "expand:{:?}:{}",
            intermediates
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            labels
                .iter()
                .map(|edge| edge_text(&ref_edge(edge)))
                .collect::<Vec<_>>()
                .join("|")
        ),
        EdgeFate::Drop => "drop".to_owned(),
        EdgeFate::Unresolved(reason) => format!("unresolved:*:*:{}", prod_reason(reason)),
    }
}

fn ref_resolution(resolution: &RefPairResolution) -> String {
    match resolution {
        RefPairResolution::Label(edge) => format!("label:{}", edge_text(edge)),
        RefPairResolution::Expand {
            intermediates,
            labels,
        } => format!(
            "expand:{intermediates:?}:{}",
            labels.iter().map(edge_text).collect::<Vec<_>>().join("|")
        ),
        RefPairResolution::Unresolved(_, _, reason) => {
            format!("unresolved:{}", ref_reason(reason))
        }
    }
}

fn prod_resolution(resolution: &PairResolution) -> String {
    match resolution {
        PairResolution::Label(edge) => format!("label:{}", edge_text(&ref_edge(edge))),
        PairResolution::Expand {
            intermediates,
            labels,
        } => format!(
            "expand:{:?}:{}",
            intermediates
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            labels
                .iter()
                .map(|edge| edge_text(&ref_edge(edge)))
                .collect::<Vec<_>>()
                .join("|")
        ),
        PairResolution::Unresolved(reason) => format!("unresolved:{}", prod_reason(reason)),
    }
}

fn assert_single_edge_image(
    source: &RefSchema,
    target: &RefSchema,
    migration: &RefMigration,
    expected: &str,
) {
    let source_edge = source.edges.iter().next().expect("one source edge");
    assert_eq!(source.edges.len(), 1);
    let reference = restrict::edge_image(target, source, migration).expect("reference image");
    let production = EdgeImage::compile(
        &prod_schema(source),
        &prod_schema(target),
        &prod_migration(migration),
    )
    .expect("production image");
    assert_eq!(ref_fate_without_hop(&reference[source_edge]), expected);
    assert_eq!(
        prod_fate(production.fate(&prod_edge(source_edge)).unwrap()),
        expected
    );
}

fn remapped_edge_image_fixture() -> (RefSchema, RefEdge, RefMigration) {
    let source_edge = RefEdge::new("a", "b", "old", Some("source"));
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .edge("a", "b", "old", Some("source"));
    let migration = RefMigration {
        surviving_verts: ["x", "y"].into_iter().map(str::to_owned).collect(),
        vertex_remap: BTreeMap::from([
            ("a".to_owned(), "x".to_owned()),
            ("b".to_owned(), "y".to_owned()),
        ]),
        ..RefMigration::default()
    };
    (source, source_edge, migration)
}

fn direct_edge_image_branch_cases() {
    let (source, source_edge, migration) = remapped_edge_image_fixture();
    let explicit = RefEdge::new("x", "y", "mapped", Some("explicit"));
    let explicit_target = RefSchema::default()
        .vertex("x", "record")
        .vertex("y", "record")
        .edge("x", "y", "mapped", Some("explicit"));
    let mut explicit_migration = migration.clone();
    explicit_migration
        .edge_remap
        .insert(source_edge, explicit.clone());
    assert_single_edge_image(
        &source,
        &explicit_target,
        &explicit_migration,
        &format!("keep:{}", edge_text(&explicit)),
    );

    let fallback = RefEdge::new("x", "y", "old", Some("source"));
    let fallback_target = RefSchema::default()
        .vertex("x", "record")
        .vertex("y", "record")
        .edge("x", "y", "old", Some("source"));
    assert_single_edge_image(
        &source,
        &fallback_target,
        &migration,
        &format!("keep:{}", edge_text(&fallback)),
    );

    let resolved = RefEdge::new("x", "y", "chosen", Some("resolver"));
    let resolver_target = RefSchema::default()
        .vertex("x", "record")
        .vertex("y", "record")
        .edge("x", "y", "chosen", Some("resolver"));
    let mut resolver_migration = migration;
    resolver_migration
        .resolver
        .insert(("x".to_owned(), "y".to_owned()), resolved.clone());
    assert_single_edge_image(
        &source,
        &resolver_target,
        &resolver_migration,
        &format!("keep:{}", edge_text(&resolved)),
    );
}

fn expansion_edge_image_branch_cases() {
    let (source, source_edge, migration) = remapped_edge_image_fixture();
    let first = RefEdge::new("x", "z", "hop", Some("first"));
    let second = RefEdge::new("z", "y", "hop", Some("second"));
    let expansion_target = RefSchema::default()
        .vertex("x", "record")
        .vertex("y", "record")
        .vertex("z", "record")
        .edge("x", "z", "hop", Some("first"))
        .edge("z", "y", "hop", Some("second"));
    let mut expansion_migration = migration.clone();
    expansion_migration
        .expansion_path
        .insert(("x".to_owned(), "y".to_owned()), vec!["z".to_owned()]);
    assert_single_edge_image(
        &source,
        &expansion_target,
        &expansion_migration,
        &format!(
            "expand:{:?}:{}|{}",
            vec!["z".to_owned()],
            edge_text(&first),
            edge_text(&second)
        ),
    );

    let unresolved_target = RefSchema::default()
        .vertex("x", "record")
        .vertex("y", "record")
        .vertex("z", "record")
        .edge("x", "z", "hop", Some("first"));
    assert_single_edge_image(
        &source,
        &unresolved_target,
        &expansion_migration,
        "unresolved:*:*:none",
    );
    let unresolved = restrict::edge_image(&unresolved_target, &source, &expansion_migration)
        .expect("unresolved hops are plan data");
    assert!(matches!(
        unresolved.get(&source_edge),
        Some(RefEdgeFate::Unresolved(src, tgt, RefUnresolvedReason::NoEdge))
            if src == "z" && tgt == "y"
    ));
    let failing = panproto_inst::contraction_plan::failing_hop(
        &prod_schema(&unresolved_target),
        &prod_migration(&expansion_migration),
        &"x".into(),
        &"y".into(),
    );
    assert_eq!((failing.0.as_ref(), failing.1.as_ref()), ("z", "y"));

    let absent = RefEdge::new("x", "y", "mapped", Some("absent"));
    let mut incoherent_migration = migration;
    incoherent_migration
        .edge_remap
        .insert(source_edge.clone(), absent.clone());
    let reference = restrict::edge_image(&expansion_target, &source, &incoherent_migration);
    assert!(matches!(
        reference,
        Err(RefPlanError::IncoherentEdgeImage { source_edge: found, image })
            if *found == source_edge && *image == absent
    ));
    let production = EdgeImage::compile(
        &prod_schema(&source),
        &prod_schema(&expansion_target),
        &prod_migration(&incoherent_migration),
    );
    assert!(matches!(
        production,
        Err(RestrictError::IncoherentEdgeImage { source_edge: found, image })
            if *found == prod_edge(&source_edge) && *image == prod_edge(&absent)
    ));
}

fn edge_image_branch_cases() {
    direct_edge_image_branch_cases();
    expansion_edge_image_branch_cases();
}

#[test]
fn edge_images_and_contraction_regions_agree_on_the_complete_release_scope() {
    let mut cases = 0usize;
    for source in release_schemas() {
        let production_schema = prod_schema(&source);
        for migration in survival_classifications(&source) {
            let production_migration = prod_migration(&migration);

            let reference_image = restrict::edge_image(&source, &source, &migration).unwrap();
            let production_image = EdgeImage::compile(
                &production_schema,
                &production_schema,
                &production_migration,
            )
            .unwrap();
            assert_eq!(reference_image.len(), production_image.fates.len());
            for (edge, expected) in &reference_image {
                let actual = production_image
                    .fate(&prod_edge(edge))
                    .expect("total production edge image");
                let expected = ref_fate_without_hop(expected);
                let actual = prod_fate(actual);
                assert_eq!(actual, expected, "edge {edge:?} under {migration:?}");
            }

            let optimized = restrict::contraction_plan(&source, &source, &migration).unwrap();
            let walked = restrict::contraction_plan_by_walks(&source, &source, &migration);
            assert_eq!(optimized, walked, "walk oracle under {migration:?}");
            let production = ContractionPlan::compile(
                &production_schema,
                &production_schema,
                &production_migration,
            )
            .unwrap();
            assert_eq!(optimized.len(), production.pairs.len());
            for (key, expected) in &optimized {
                let actual = production
                    .pairs
                    .get(&(key.0.as_str().into(), key.1.as_str().into()))
                    .expect("same pair domain");
                assert_eq!(
                    actual.target,
                    (
                        expected.target.0.as_str().into(),
                        expected.target.1.as_str().into()
                    )
                );
                assert_eq!(
                    actual.region.iter().map(ref_edge).collect::<BTreeSet<_>>(),
                    expected.region
                );
                assert_eq!(actual.bounded, expected.bounded);
                assert_eq!(
                    prod_resolution(&actual.resolution),
                    ref_resolution(&expected.resolution)
                );
            }
            cases += 1;
        }
    }
    assert_eq!(cases, 57 * 27);
    edge_image_branch_cases();
}

/// The plan of every severing migration of the release scope, by the
/// optimized reference, by explicit walks and by production.
#[test]
fn severed_plans_agree_on_the_complete_release_scope() {
    let mut cases = 0usize;
    for source in release_schemas() {
        let production_schema = prod_schema(&source);
        for migration in severed_migrations(&source) {
            let plan = RestrictPlan::compile(
                &production_schema,
                &production_schema,
                &prod_migration(&migration),
            )
            .unwrap();
            let fates = restrict::edge_image(&source, &source, &migration).unwrap();
            assert_eq!(fates.len(), plan.edge_image.fates.len());
            for (edge, expected) in &fates {
                assert_eq!(
                    prod_fate(plan.edge_image.fate(&prod_edge(edge)).unwrap()),
                    ref_fate_without_hop(expected),
                    "edge {edge:?} under {migration:?}"
                );
            }
            let pairs = restrict::contraction_plan(&source, &source, &migration).unwrap();
            assert_eq!(
                pairs,
                restrict::contraction_plan_by_walks(&source, &source, &migration),
                "walk oracle under {migration:?}"
            );
            assert_eq!(pairs.len(), plan.contraction.pairs.len());
            for (key, expected) in &pairs {
                let actual = plan
                    .contraction
                    .pair(&key.0.as_str().into(), &key.1.as_str().into())
                    .expect("same pair domain");
                assert_eq!(
                    actual.region.iter().map(ref_edge).collect::<BTreeSet<_>>(),
                    expected.region
                );
                assert!(
                    actual.region.iter().all(|edge| !plan.severs(edge)),
                    "a region holds a severed edge"
                );
                assert_eq!(actual.bounded, expected.bounded);
                assert_eq!(
                    prod_resolution(&actual.resolution),
                    ref_resolution(&expected.resolution)
                );
            }
            assert!(!plan.preserves_tree_shape());
            cases += 1;
        }
    }
    println!("{cases} severed plans");
    assert_eq!(cases, 27 * 416);
}

/// Graph get with severed edges is graph get of the graph without their
/// elements, which the complement holds among its dropped edges; synthesized
/// ids start above the whole source.
#[test]
fn severed_graph_get_agrees_on_the_complete_release_scope() {
    let mut compared = 0usize;
    let mut successful = 0usize;
    for source in release_schemas() {
        let production_schema = prod_schema(&source);
        let graphs: Vec<RefGraph> = release_graphs(&source)
            .iter()
            .flat_map(|graph| [decorated(graph), graph.clone()])
            .collect();
        for migration in severed_migrations(&source) {
            let plan = RestrictPlan::compile(
                &production_schema,
                &production_schema,
                &prod_migration(&migration),
            )
            .unwrap();
            // The migration on the schema without the severed edges, run on
            // the graph without their elements.
            let cut_schema = restrict::without_severed(&source, &migration);
            let uncut = RefMigration {
                severed: BTreeSet::new(),
                ..migration.clone()
            };
            for graph in &graphs {
                let reference = restrict::get(&source, &source, &migration, &NoValueLayer, graph);
                let production = graph_restrict_with_plan(&prod_graph(graph), &plan);
                let mut pruned = graph.clone();
                pruned
                    .edges
                    .retain(|_, edge| !migration.severed.contains(&edge.label));
                let by_pruning =
                    restrict::get(&cut_schema, &source, &uncut, &NoValueLayer, &pruned);
                match (reference, production, by_pruning) {
                    (Ok((view, complement)), Ok(production), Ok(by_pruning)) => {
                        assert_eq!(ref_graph(&production.0), view, "{graph:?} {migration:?}");
                        assert_eq!(
                            ref_complement(&production.1),
                            complement,
                            "{graph:?} {migration:?}"
                        );
                        // Equal modulo synthesis keys: the nodes, the kept
                        // edges under their ids, and the synthesized edges by
                        // key.
                        let by_key = |view: &RefGraph, complement: &RefComplement| {
                            let kept: BTreeMap<u32, RefGEdge> = view
                                .edges
                                .iter()
                                .filter(|(id, _)| !complement.synthesized_edges.contains_key(id))
                                .map(|(id, edge)| (*id, edge.clone()))
                                .collect();
                            let made: BTreeMap<RefSynthKey, RefGEdge> = complement
                                .synthesized_edges
                                .iter()
                                .map(|(id, key)| (key.clone(), view.edges[id].clone()))
                                .collect();
                            (view.nodes.clone(), kept, made)
                        };
                        assert_eq!(
                            by_key(&view, &complement),
                            by_key(&by_pruning.0, &by_pruning.1)
                        );
                        let mut dropped = by_pruning.1.dropped_edges.clone();
                        dropped.extend(
                            graph
                                .edges
                                .iter()
                                .filter(|(_, edge)| migration.severed.contains(&edge.label))
                                .map(|(id, edge)| (*id, edge.clone())),
                        );
                        assert_eq!(complement.dropped_edges, dropped);
                        assert_eq!(complement.dropped_nodes, by_pruning.1.dropped_nodes);
                        successful += 1;
                    }
                    (Err(reference), Err(production), Err(by_pruning)) => {
                        assert_eq!(production_error(&production), reference_error(&reference));
                        assert_eq!(reference_error(&reference), reference_error(&by_pruning));
                    }
                    outcome => panic!("{graph:?} under {migration:?}: {outcome:?}"),
                }
                compared += 1;
            }
        }
    }
    println!("{compared} severed graph gets, {successful} successful");
    assert!(successful > 0);
}

/// Tree get with severed edges agrees with the reference, and its view is the
/// root component of the graph view.
#[test]
fn severed_tree_get_is_the_root_component_of_graph_get() {
    let mut compared = 0usize;
    let mut successful = 0usize;
    for source in release_schemas() {
        let production_schema = prod_schema(&source);
        let all = trees(&source, 4);
        for migration in severed_migrations(&source) {
            let production_migration = prod_migration(&migration);
            let plan = RestrictPlan::compile(
                &production_schema,
                &production_schema,
                &production_migration,
            )
            .unwrap();
            let reference_plan = restrict::compile(&source, &source, &migration).unwrap();
            let lens = RefGraphLens::new(
                &source,
                &source,
                &migration,
                &reference_plan,
                &BTreeMap::new(),
                &NoValueLayer,
            )
            .unwrap();
            for tree in &all {
                let production = prod_tree(tree);
                let view = wtype_restrict_with_plan(&production, &plan);
                match (
                    &view,
                    tree_component_view(&lens, tree).expect("a fanless tree"),
                ) {
                    (Ok((view, _)), Ok(expected)) => {
                        assert_eq!(ref_tree(view), expected, "{tree:?} under {migration:?}");
                        let graph = GInstance::from_wtype(&production).unwrap();
                        if let Ok((graph_view, _)) = graph_restrict_with_plan(&graph, &plan) {
                            let component =
                                root_component(&graph_view, &production_schema, tree.root);
                            assert_eq!(ref_tree(view).nodes, component.nodes);
                            assert_eq!(
                                view.arcs
                                    .iter()
                                    .map(|(p, c, e)| (*p, *c, ref_edge(e)))
                                    .collect::<BTreeSet<_>>(),
                                component.arcs.iter().cloned().collect::<BTreeSet<_>>()
                            );
                        }
                        successful += 1;
                    }
                    // The engines meet the refusals of a tree in different
                    // orders, so only which of them refuse is compared.
                    (Err(production), Err(reference)) => assert_eq!(
                        matches!(production, RestrictError::RootPruned),
                        matches!(reference, RefRestrictError::RootPruned { .. }),
                        "{tree:?} under {migration:?}"
                    ),
                    (production, reference) => {
                        panic!("{tree:?} under {migration:?}: {production:?} / {reference:?}")
                    }
                }
                compared += 1;
            }
        }
    }
    println!("{compared} severed tree gets, {successful} successful");
    assert!(successful > 0);
}

#[test]
fn a_severed_edge_is_a_source_edge_without_an_explicit_image() {
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .edge("a", "b", "prop", Some("x"));
    let x = RefEdge::new("a", "b", "prop", Some("x"));
    let identity = RefMigration {
        surviving_verts: ["a", "b"].into_iter().map(str::to_owned).collect(),
        ..RefMigration::default()
    };
    let mut mapped = identity.clone();
    mapped.severed.insert(x.clone());
    mapped.edge_remap.insert(x.clone(), x.clone());
    assert!(matches!(
        restrict::compile(&source, &source, &mapped),
        Err(RefPlanError::SeveredEdgeHasImage { .. })
    ));
    let schema = prod_schema(&source);
    assert!(matches!(
        RestrictPlan::compile(&schema, &schema, &prod_migration(&mapped)),
        Err(RestrictError::SeveredEdgeHasImage { edge, image })
            if *edge == prod_edge(&x) && *image == prod_edge(&x)
    ));
    let mut undeclared = identity;
    undeclared
        .severed
        .insert(RefEdge::new("a", "b", "prop", Some("y")));
    assert!(matches!(
        restrict::compile(&source, &source, &undeclared),
        Err(RefPlanError::UndeclaredSeveredEdge { .. })
    ));
    assert!(matches!(
        RestrictPlan::compile(&schema, &schema, &prod_migration(&undeclared)),
        Err(RestrictError::UndeclaredSeveredEdge { .. })
    ));
}

/// The resolver names the image of an edge with no parallel edge that is not
/// severed: a severed parallel edge does not count.
#[test]
fn a_severed_parallel_edge_leaves_the_resolver_one_edge_to_name() {
    let (x, y) = (
        RefEdge::new("a", "b", "prop", Some("x")),
        RefEdge::new("a", "b", "prop", Some("y")),
    );
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .edge("a", "b", "prop", Some("x"))
        .edge("a", "b", "prop", Some("y"));
    let target = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .edge("a", "b", "prop", Some("z"));
    let z = RefEdge::new("a", "b", "prop", Some("z"));
    let mut migration = RefMigration {
        surviving_verts: ["a", "b"].into_iter().map(str::to_owned).collect(),
        resolver: BTreeMap::from([(("a".to_owned(), "b".to_owned()), z.clone())]),
        ..RefMigration::default()
    };
    for (severed, kept) in [(None, None), (Some(&y), Some(&x)), (Some(&x), Some(&y))] {
        migration.severed = severed.into_iter().cloned().collect();
        let plan = RestrictPlan::compile(
            &prod_schema(&source),
            &prod_schema(&target),
            &prod_migration(&migration),
        )
        .unwrap();
        let reference = restrict::edge_image(&target, &source, &migration).unwrap();
        for edge in [&x, &y] {
            let expected = if kept == Some(edge) {
                format!("keep:{}", edge_text(&z))
            } else {
                "drop".to_owned()
            };
            assert_eq!(ref_fate(&reference[edge]), expected);
            assert_eq!(
                prod_fate(plan.edge_image.fate(&prod_edge(edge)).unwrap()),
                expected
            );
        }
    }
}

fn add_pair_state(
    mut schema: RefSchema,
    migration: &mut RefMigration,
    src: &str,
    tgt: &str,
    stem: &str,
    state: PairState,
) -> RefSchema {
    for index in 0..state.edge_count() {
        schema = schema.edge(src, tgt, "prop", Some(&format!("{stem}{index}")));
    }
    if state.has_resolver() {
        migration.resolver.insert(
            (src.to_owned(), tgt.to_owned()),
            RefEdge::new(src, tgt, "prop", Some(&format!("{stem}0"))),
        );
    }
    schema
}

fn resolution_case(case: PairResolutionCase) -> (RefSchema, RefMigration) {
    let mut migration = RefMigration::default();
    let mut schema = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record");
    schema = add_pair_state(schema, &mut migration, "a", "b", "ab", case.direct);
    schema = add_pair_state(schema, &mut migration, "a", "c", "ac", case.first);
    schema = add_pair_state(schema, &mut migration, "c", "b", "cb", case.second);
    match case.expansion {
        ExpansionState::Absent => {}
        ExpansionState::Empty => {
            migration
                .expansion_path
                .insert(("a".to_owned(), "b".to_owned()), Vec::new());
        }
        ExpansionState::ViaC => {
            migration
                .expansion_path
                .insert(("a".to_owned(), "b".to_owned()), vec!["c".to_owned()]);
        }
    }
    (schema, migration)
}

#[test]
fn pair_resolution_precedence_and_first_failure_agree() {
    let cases = pair_resolution_cases();
    let mut outcomes = BTreeMap::<String, usize>::new();
    for case in &cases {
        let (target, migration) = resolution_case(*case);
        let production_target = prod_schema(&target);
        let production_migration = prod_migration(&migration);
        let reference = restrict::resolve_pair(&target, &migration, "a", "b");
        let production = resolve_pair(
            &production_target,
            &production_migration,
            &"a".into(),
            &"b".into(),
        );
        let expected = ref_resolution(&reference);
        *outcomes
            .entry(expected.split(':').next().unwrap().to_owned())
            .or_default() += 1;
        assert_eq!(prod_resolution(&production), expected, "{case:?}");
        if let RefPairResolution::Unresolved(source, target, _) = &reference {
            let actual = panproto_inst::contraction_plan::failing_hop(
                &production_target,
                &production_migration,
                &"a".into(),
                &"b".into(),
            );
            assert_eq!(
                (actual.0.to_string(), actual.1.to_string()),
                (source.clone(), target.clone()),
                "first failing hop for {case:?}"
            );
        }
    }
    assert_eq!(cases.len(), 375);
    assert_eq!(
        outcomes,
        BTreeMap::from([
            ("expand".to_owned(), 18),
            ("label".to_owned(), 225),
            ("unresolved".to_owned(), 132)
        ])
    );
}

/// The production value of a reference value. The restrict scopes hold
/// booleans, integers, float bit patterns, strings, byte strings, tokens,
/// links, explicit nulls, records, lists and labelled nulls; any other value
/// fails the test.
fn prod_value(value: &RefValue) -> Value {
    match value {
        RefValue::Bool(b) => Value::Bool(*b),
        RefValue::Int(i) => Value::Int(*i),
        RefValue::Float(bits) => Value::Float(f64::from_bits(*bits)),
        RefValue::Str(s) => Value::Str(s.clone()),
        RefValue::Bytes(b) => Value::Bytes(b.clone()),
        RefValue::CidLink(s) => Value::CidLink(s.clone()),
        RefValue::Token(s) => Value::Token(s.clone()),
        RefValue::Null => Value::Null,
        RefValue::Unknown(fields) => Value::Unknown(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), prod_value(v)))
                .collect(),
        ),
        RefValue::List(items) => Value::List(items.iter().map(prod_value).collect()),
        RefValue::LabeledNull(id) => Value::LabeledNull(*id),
        other => panic!("the restrict scopes hold no value {other:?}"),
    }
}

/// The reference value of a production value: the left inverse of
/// [`prod_value`] on its image.
fn ref_value(value: &Value) -> RefValue {
    match value {
        Value::Bool(b) => RefValue::Bool(*b),
        Value::Int(i) => RefValue::Int(*i),
        Value::Float(f) => RefValue::Float(f.to_bits()),
        Value::Str(s) => RefValue::Str(s.clone()),
        Value::Bytes(b) => RefValue::Bytes(b.clone()),
        Value::CidLink(s) => RefValue::CidLink(s.clone()),
        Value::Token(s) => RefValue::Token(s.clone()),
        Value::Null => RefValue::Null,
        Value::Unknown(fields) => RefValue::Unknown(
            fields
                .iter()
                .map(|(k, v)| (k.clone(), ref_value(v)))
                .collect(),
        ),
        Value::List(items) => RefValue::List(items.iter().map(ref_value).collect()),
        Value::LabeledNull(id) => RefValue::LabeledNull(*id),
        other => panic!("the restrict scopes hold no value {other:?}"),
    }
}

fn prod_presence(presence: &RefPresence) -> FieldPresence {
    match presence {
        RefPresence::Present(value) => FieldPresence::Present(prod_value(value)),
        RefPresence::Null => FieldPresence::Null,
        RefPresence::Absent => FieldPresence::Absent,
    }
}

fn ref_presence(presence: &FieldPresence) -> RefPresence {
    match presence {
        FieldPresence::Present(value) => RefPresence::Present(ref_value(value)),
        FieldPresence::Null => RefPresence::Null,
        FieldPresence::Absent => RefPresence::Absent,
    }
}

fn ref_fields<'a>(
    fields: impl IntoIterator<Item = (&'a String, &'a Value)>,
) -> BTreeMap<String, RefValue> {
    fields
        .into_iter()
        .map(|(key, value)| (key.clone(), ref_value(value)))
        .collect()
}

const fn ref_shape(shape: &NodeShape) -> RefNodeShape {
    match shape {
        NodeShape::Plain => RefNodeShape::Plain,
        NodeShape::List => RefNodeShape::List,
        NodeShape::HyperEdge => RefNodeShape::HyperEdge,
        NodeShape::XmlElement { .. } | NodeShape::XmlTextSegment => {
            panic!("the restrict scopes hold no XML node")
        }
    }
}

const fn prod_shape(shape: &RefNodeShape) -> NodeShape {
    match shape {
        RefNodeShape::Plain => NodeShape::Plain,
        RefNodeShape::List => NodeShape::List,
        RefNodeShape::HyperEdge => NodeShape::HyperEdge,
        RefNodeShape::XmlElement(_) | RefNodeShape::XmlTextSegment => {
            panic!("the restrict scopes hold no XML node")
        }
    }
}

/// The reference node of a production node: id, anchor, value,
/// discriminator, fields, position, shape and annotations.
fn ref_node(node: &Node) -> RefNode {
    let mut out = RefNode::new(node.id, &node.anchor);
    out.value = node.value.as_ref().map(ref_presence);
    out.discriminator = node.discriminator.as_ref().map(ToString::to_string);
    out.fields = ref_fields(&node.extra_fields);
    out.position = node.position;
    out.shape = ref_shape(&node.shape);
    out.annotations = ref_fields(&node.annotations);
    out
}

/// The production node of a reference node; the inverse of [`ref_node`].
fn prod_node(node: &RefNode) -> Node {
    let mut out = Node::new(node.id, node.anchor.as_str());
    out.value = node.value.as_ref().map(prod_presence);
    out.discriminator = node.discriminator.as_deref().map(Into::into);
    out.extra_fields = node
        .fields
        .iter()
        .map(|(key, value)| (key.clone(), prod_value(value)))
        .collect();
    out.position = node.position;
    out.shape = prod_shape(&node.shape);
    out.annotations = node
        .annotations
        .iter()
        .map(|(key, value)| (key.clone(), prod_value(value)))
        .collect();
    out
}

fn ref_tree(tree: &WInstance) -> RefTree {
    RefTree {
        nodes: tree
            .nodes
            .iter()
            .map(|(id, node)| (*id, ref_node(node)))
            .collect(),
        arcs: tree
            .arcs
            .iter()
            .map(|(parent, child, edge)| (*parent, *child, ref_edge(edge)))
            .collect(),
        fans: tree
            .fans
            .iter()
            .map(|fan| RefFan {
                parent: fan.parent,
                hyper_edge: fan.hyper_edge_id.clone(),
                children: fan
                    .children
                    .iter()
                    .map(|(label, child)| (label.clone(), *child))
                    .collect(),
            })
            .collect(),
        root: tree.root,
    }
}

fn ref_graph(graph: &GInstance) -> RefGraph {
    RefGraph {
        nodes: graph
            .nodes()
            .iter()
            .map(|(id, node)| (*id, ref_node(node)))
            .collect(),
        edges: graph
            .edges()
            .iter()
            .map(|(id, edge)| {
                (
                    id.0,
                    RefGEdge {
                        src: edge.src,
                        tgt: edge.tgt,
                        label: ref_edge(&edge.edge),
                        position: edge.position,
                    },
                )
            })
            .collect(),
    }
}

fn prod_graph(graph: &RefGraph) -> GInstance {
    let mut out = GInstance::new();
    for node in graph.nodes.values() {
        out.insert_node(prod_node(node)).unwrap();
    }
    for (id, edge) in &graph.edges {
        out.insert_edge(
            EdgeId(*id),
            GEdge::new(edge.src, edge.tgt, prod_edge(&edge.label)).with_position(edge.position),
        )
        .unwrap();
    }
    out
}

fn ref_synth_key(key: &SynthKey) -> RefSynthKey {
    match key {
        SynthKey::Contract { src, tgt, edge } => RefSynthKey::Contract {
            src: *src,
            tgt: *tgt,
            edge: ref_edge(edge),
        },
        SynthKey::Expand { source_edge, hop } => RefSynthKey::Expand {
            source_edge: source_edge.0,
            hop: *hop,
        },
        SynthKey::ContractExpand { src, tgt, hop } => RefSynthKey::ContractExpand {
            src: *src,
            tgt: *tgt,
            hop: *hop,
        },
        other => panic!("key outside restrict scope: {other:?}"),
    }
}

fn ref_complement(complement: &GraphComplement) -> RefComplement {
    let IdFloor { node, edge } = complement.id_floor;
    RefComplement {
        dropped_nodes: complement
            .dropped_nodes
            .iter()
            .map(|(id, node)| (*id, ref_node(node)))
            .collect(),
        dropped_edges: complement
            .dropped_edges
            .iter()
            .map(|(id, edge)| {
                (
                    id.0,
                    RefGEdge {
                        src: edge.src,
                        tgt: edge.tgt,
                        label: ref_edge(&edge.edge),
                        position: edge.position,
                    },
                )
            })
            .collect(),
        original_edges: complement
            .original_edges
            .iter()
            .map(|(id, edge)| {
                (
                    id.0,
                    RefGEdge {
                        src: edge.src,
                        tgt: edge.tgt,
                        label: ref_edge(&edge.edge),
                        position: edge.position,
                    },
                )
            })
            .collect(),
        original_anchors: complement
            .original_anchors
            .iter()
            .map(|(id, anchor)| (*id, anchor.to_string()))
            .collect(),
        original_fields: complement
            .original_extra_fields
            .iter()
            .map(|(id, fields)| (*id, ref_fields(fields)))
            .collect(),
        original_values: complement
            .original_values
            .iter()
            .map(|(id, value)| (*id, value.as_ref().map(ref_presence)))
            .collect(),
        synthesized_nodes: complement
            .synthesized_nodes
            .iter()
            .map(|(id, key)| (*id, ref_synth_key(key)))
            .collect(),
        synthesized_edges: complement
            .synthesized_edges
            .iter()
            .map(|(id, key)| (id.0, ref_synth_key(key)))
            .collect(),
        floor: (node, edge),
        identity: None,
    }
}

fn production_error(error: &RestrictError) -> String {
    match error {
        RestrictError::At { key, error } => {
            format!(
                "at:{}:{}:{}:{}",
                key.stage,
                key.id,
                key.id2,
                production_error(error)
            )
        }
        RestrictError::NoEdgeFound { src, tgt } => format!("none:{src}>{tgt}"),
        RestrictError::AmbiguousEdge { src, tgt, count } => {
            format!("ambiguous:{src}>{tgt}:{count}")
        }
        RestrictError::IncoherentEdgeImage { source_edge, .. } => {
            format!("incoherent:{}", edge_text(&ref_edge(source_edge)))
        }
        other => format!("other:{other:?}"),
    }
}

fn reference_error(error: &RefRestrictError) -> String {
    match error {
        RefRestrictError::At { key, error } => {
            let payload = reference_engine_error(error);
            format!("at:{}:{}:{}:{payload}", key.stage, key.id, key.id2)
        }
        other => format!("other:{other:?}"),
    }
}

fn reference_engine_error(error: &RefEngineError) -> String {
    match error {
        RefEngineError::NoEdgeFound { src, tgt } => format!("none:{src}>{tgt}"),
        RefEngineError::AmbiguousEdge { src, tgt, count } => {
            format!("ambiguous:{src}>{tgt}:{count}")
        }
        RefEngineError::IncoherentEdgeImage { label } => {
            format!("incoherent:{}", edge_text(label))
        }
        other => format!("other:{other:?}"),
    }
}

fn reference_unlocated_error(error: &RefRestrictError) -> String {
    match error {
        RefRestrictError::At { error, .. } => reference_engine_error(error),
        other => format!("other:{other:?}"),
    }
}

/// The graph with every node carrying a value, a discriminator, a field and an
/// annotation derived from its id, so that the view and complement
/// comparisons observe node payloads.
fn decorated(graph: &RefGraph) -> RefGraph {
    let mut out = graph.clone();
    for node in out.nodes.values_mut() {
        let id = i64::from(node.id);
        node.value = Some(RefPresence::Present(RefValue::Int(id)));
        node.discriminator = Some(format!("d{id}"));
        node.fields
            .insert("f".to_owned(), RefValue::Str(format!("field {id}")));
        node.annotations
            .insert("note".to_owned(), RefValue::Bool(id % 2 == 0));
    }
    out
}

#[test]
fn graph_get_and_covered_reachability_agree_on_three_node_carriers() {
    let mut compared = 0usize;
    let mut successful = 0usize;
    for source in release_schemas() {
        let production_schema = prod_schema(&source);
        for migration in survival_classifications(&source) {
            let production_migration = prod_migration(&migration);
            let production_plan = RestrictPlan::compile(
                &production_schema,
                &production_schema,
                &production_migration,
            )
            .unwrap();
            for graph in release_graphs(&source)
                .into_iter()
                .flat_map(|graph| [decorated(&graph), graph])
            {
                let reference = restrict::get(&source, &source, &migration, &NoValueLayer, &graph);
                let production = graph_restrict_with_plan(&prod_graph(&graph), &production_plan);
                match (reference, production) {
                    (Ok((reference_view, reference_complement)), Ok((view, complement))) => {
                        assert_eq!(
                            ref_graph(&view),
                            reference_view,
                            "{graph:?} under {migration:?}"
                        );
                        assert_eq!(
                            ref_complement(&complement),
                            reference_complement,
                            "complement for {graph:?} under {migration:?}"
                        );
                        for (id, node) in &reference_view.nodes {
                            if let Some(original) = graph.nodes.get(id) {
                                assert_eq!(
                                    (&node.value, &node.fields, &node.annotations),
                                    (&original.value, &original.fields, &original.annotations),
                                    "a kept node keeps its payload without a value program"
                                );
                            }
                        }
                        let surviving = reference_view.nodes.keys().copied().collect();
                        let walked = restrict::realized_pairs_by_walks(&graph, &surviving);
                        let synthesized: BTreeSet<(u32, u32)> = reference_complement
                            .synthesized_edges
                            .values()
                            .filter_map(|key| match key {
                                RefSynthKey::Contract { src, tgt, .. }
                                | RefSynthKey::ContractExpand { src, tgt, .. } => {
                                    Some((*src, *tgt))
                                }
                                RefSynthKey::Expand { .. } => None,
                            })
                            .collect();
                        assert_eq!(synthesized, walked, "realized pair census for {graph:?}");
                        successful += 1;
                    }
                    (Err(reference), Err(production)) => assert_eq!(
                        production_error(&production),
                        reference_error(&reference),
                        "refusal for {graph:?} under {migration:?}"
                    ),
                    (reference, production) => panic!(
                        "engines disagree for {graph:?} under {migration:?}: {reference:?} / {production:?}"
                    ),
                }
                compared += 1;
            }
        }
    }
    assert_eq!(compared, 2 * 12_366, "each graph bare and decorated");
    assert!(successful > 0);
}

struct DirectFateFixture {
    source: RefSchema,
    tree: RefTree,
    graph: RefGraph,
    production_tree: WInstance,
}

fn direct_fate_fixture() -> DirectFateFixture {
    let edge = RefEdge::new("a", "b", "prop", Some("child"));
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .edge("a", "b", "prop", Some("child"));
    let tree = RefTree {
        nodes: BTreeMap::from([(0, RefNode::new(0, "a")), (1, RefNode::new(1, "b"))]),
        arcs: vec![(0, 1, edge.clone())],
        fans: Vec::new(),
        root: 0,
    };
    let graph = RefGraph {
        nodes: tree.nodes.clone(),
        edges: BTreeMap::from([(
            0,
            RefGEdge {
                src: 0,
                tgt: 1,
                label: edge.clone(),
                position: None,
            },
        )]),
    };
    let production_tree = WInstance::new(
        tree.nodes
            .values()
            .map(|node| (node.id, prod_node(node)))
            .collect(),
        vec![(0, 1, prod_edge(&edge))],
        Vec::new(),
        0,
        "a".into(),
    );
    DirectFateFixture {
        source,
        tree,
        graph,
        production_tree,
    }
}

fn drop_fate_runs_through_graph_and_tree_engines(fixture: &DirectFateFixture) {
    let drop_target = RefSchema::default().vertex("a", "record");
    let drop_migration = RefMigration {
        surviving_verts: BTreeSet::from(["a".to_owned()]),
        ..RefMigration::default()
    };
    let drop_reference_plan =
        restrict::compile(&fixture.source, &drop_target, &drop_migration).unwrap();
    let drop_production_plan = RestrictPlan::compile(
        &prod_schema(&fixture.source),
        &prod_schema(&drop_target),
        &prod_migration(&drop_migration),
    )
    .unwrap();
    let semantics = BTreeMap::new();
    let drop_lens = RefGraphLens::new(
        &fixture.source,
        &drop_target,
        &drop_migration,
        &drop_reference_plan,
        &semantics,
        &NoValueLayer,
    )
    .unwrap();
    let (expected_tree, _, _) = reference_tree_get(&drop_lens, &fixture.tree)
        .expect("valid source tree")
        .expect("drop case restricts");
    let (actual_tree, _) =
        wtype_restrict_with_plan(&fixture.production_tree, &drop_production_plan)
            .expect("production drop case restricts");
    assert_eq!(ref_tree(&actual_tree), expected_tree);
    let (expected_graph, _) = restrict::get(
        &fixture.source,
        &drop_target,
        &drop_migration,
        &NoValueLayer,
        &fixture.graph,
    )
    .expect("reference graph drop");
    let (actual_graph, _) =
        graph_restrict_with_plan(&prod_graph(&fixture.graph), &drop_production_plan)
            .expect("production graph drop");
    assert_eq!(ref_graph(&actual_graph), expected_graph);
}

fn unresolved_fate_runs_through_graph_and_tree_engines(fixture: &DirectFateFixture) {
    let unresolved_target = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record");
    let unresolved_migration = RefMigration {
        surviving_verts: BTreeSet::from(["a".to_owned(), "b".to_owned()]),
        expansion_path: BTreeMap::from([(("a".to_owned(), "b".to_owned()), Vec::new())]),
        ..RefMigration::default()
    };
    let unresolved_reference_plan =
        restrict::compile(&fixture.source, &unresolved_target, &unresolved_migration).unwrap();
    let unresolved_production_plan = RestrictPlan::compile(
        &prod_schema(&fixture.source),
        &prod_schema(&unresolved_target),
        &prod_migration(&unresolved_migration),
    )
    .unwrap();
    let semantics = BTreeMap::new();
    let unresolved_lens = RefGraphLens::new(
        &fixture.source,
        &unresolved_target,
        &unresolved_migration,
        &unresolved_reference_plan,
        &semantics,
        &NoValueLayer,
    )
    .unwrap();
    let expected_tree_error = reference_tree_get(&unresolved_lens, &fixture.tree)
        .expect("valid source tree")
        .expect_err("unresolved tree edge refuses");
    let actual_tree_error =
        wtype_restrict_with_plan(&fixture.production_tree, &unresolved_production_plan)
            .expect_err("production unresolved tree edge refuses");
    assert_eq!(
        production_error(&actual_tree_error),
        reference_unlocated_error(&expected_tree_error)
    );
    let expected_graph_error = restrict::get(
        &fixture.source,
        &unresolved_target,
        &unresolved_migration,
        &NoValueLayer,
        &fixture.graph,
    )
    .expect_err("unresolved graph edge refuses");
    let actual_graph_error =
        graph_restrict_with_plan(&prod_graph(&fixture.graph), &unresolved_production_plan)
            .expect_err("production unresolved graph edge refuses");
    assert_eq!(
        production_error(&actual_graph_error),
        reference_error(&expected_graph_error)
    );
}

fn drop_and_unresolved_fates_run_through_graph_and_tree_engines() {
    let fixture = direct_fate_fixture();
    drop_fate_runs_through_graph_and_tree_engines(&fixture);
    unresolved_fate_runs_through_graph_and_tree_engines(&fixture);
}

fn prod_tree(tree: &RefTree) -> WInstance {
    let schema_root = tree.nodes[&tree.root].anchor.as_str();
    WInstance::new(
        tree.nodes
            .values()
            .map(|node| (node.id, prod_node(node)))
            .collect(),
        tree.arcs
            .iter()
            .map(|(parent, child, edge)| (*parent, *child, prod_edge(edge)))
            .collect(),
        tree.fans
            .iter()
            .map(|fan| Fan {
                hyper_edge_id: fan.hyper_edge.clone(),
                parent: fan.parent,
                children: fan.children.clone().into_iter().collect(),
            })
            .collect(),
        tree.root,
        schema_root.into(),
    )
}

/// The component of a graph view that hangs from `root`, read as a tree.
fn root_component(view: &GInstance, schema: &Schema, root: u32) -> RefTree {
    let trees = view.to_wtypes(schema).expect("the view is a forest");
    let tree = trees
        .iter()
        .find(|tree| tree.root == root)
        .expect("the root survives");
    ref_tree(tree)
}

/// The source trees of the Drop-between-survivors carrier over `a -> b -> c`.
fn chain_trees() -> Vec<RefTree> {
    let ab = RefEdge::new("a", "b", "prop", Some("ab"));
    let bc = RefEdge::new("b", "c", "prop", Some("bc"));
    let tree = |nodes: &[(u32, &str)], arcs: &[(u32, u32, &RefEdge)]| RefTree {
        nodes: nodes
            .iter()
            .map(|(id, anchor)| (*id, RefNode::new(*id, anchor)))
            .collect(),
        arcs: arcs
            .iter()
            .map(|(parent, child, edge)| (*parent, *child, (*edge).clone()))
            .collect(),
        fans: Vec::new(),
        root: 0,
    };
    vec![
        tree(&[(0, "a")], &[]),
        tree(&[(0, "a"), (1, "b")], &[(0, 1, &ab)]),
        tree(&[(0, "a"), (1, "b"), (2, "c")], &[(0, 1, &ab), (1, 2, &bc)]),
        tree(
            &[(0, "a"), (1, "b"), (2, "b"), (3, "c"), (4, "c")],
            &[(0, 1, &ab), (0, 2, &ab), (1, 3, &bc), (2, 4, &bc)],
        ),
    ]
}

/// Tree and graph get on every Keep/Drop assignment to the two arcs of
/// `a -> b -> c`, all three vertices surviving.
///
/// With no `Drop` between survivors the plan preserves tree shape and the tree
/// view is the graph view read as a tree. With one, the tree engine drops the
/// arc's subtree while the graph engine drops the edge alone: the tree view is
/// then exactly the root component of the graph view, and the reference tree
/// lens is undefined. Returns the number of shape-breaking observations.
fn drop_between_survivors_relates_tree_and_graph_views() -> usize {
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .edge("a", "b", "prop", Some("ab"))
        .edge("b", "c", "prop", Some("bc"));
    let semantics = BTreeMap::new();
    let mut divergent = 0usize;
    let mut observations = 0usize;
    for keep_ab in [true, false] {
        for keep_bc in [true, false] {
            let mut target = RefSchema::default()
                .vertex("a", "record")
                .vertex("b", "record")
                .vertex("c", "record");
            if keep_ab {
                target = target.edge("a", "b", "prop", Some("ab"));
            }
            if keep_bc {
                target = target.edge("b", "c", "prop", Some("bc"));
            }
            let migration = RefMigration {
                surviving_verts: ["a", "b", "c"].into_iter().map(str::to_owned).collect(),
                ..RefMigration::default()
            };
            let reference_plan = restrict::compile(&source, &target, &migration).unwrap();
            let production_target = prod_schema(&target);
            let production_plan = RestrictPlan::compile(
                &prod_schema(&source),
                &production_target,
                &prod_migration(&migration),
            )
            .unwrap();
            let shape_preserving = keep_ab && keep_bc;
            assert_eq!(production_plan.preserves_tree_shape(), shape_preserving);
            let lens = RefGraphLens::new(
                &source,
                &target,
                &migration,
                &reference_plan,
                &semantics,
                &NoValueLayer,
            )
            .unwrap();
            for tree in chain_trees() {
                let source_graph = GInstance::from_wtype(&prod_tree(&tree)).unwrap();
                let (expected_graph, _) = restrict::get(
                    &source,
                    &target,
                    &migration,
                    &NoValueLayer,
                    &ref_graph(&source_graph),
                )
                .expect("reference graph get");
                let (graph_view, _) =
                    graph_restrict_with_plan(&source_graph, &production_plan).unwrap();
                assert_eq!(ref_graph(&graph_view), expected_graph, "{tree:?}");
                let (tree_view, _) =
                    wtype_restrict_with_plan(&prod_tree(&tree), &production_plan).unwrap();
                assert_eq!(
                    ref_tree(&tree_view),
                    root_component(&graph_view, &production_target, tree.root),
                    "tree view is the root component of the graph view: {tree:?}, keep ab {keep_ab}, keep bc {keep_bc}"
                );
                let reference_tree = reference_tree_get(&lens, &tree);
                if shape_preserving {
                    let (expected_tree, _, _) = reference_tree
                        .expect("shape-preserving plan")
                        .expect("reference tree get");
                    assert_eq!(ref_tree(&tree_view), expected_tree, "{tree:?}");
                } else {
                    assert!(reference_tree.is_none(), "reference tree lens is undefined");
                    if graph_view.nodes().len() != tree_view.nodes.len() {
                        divergent += 1;
                    }
                }
                observations += 1;
            }
        }
    }
    assert_eq!(observations, 16);
    divergent
}

/// The witness: `a -> b` dropped between survivors, `b -> c` kept, on
/// the tree `0 -> 1 -> 2`. The tree engine removes arc `1 -> 2` with the
/// subtree of `1`; the graph engine keeps edge `1 -> 2`.
fn drop_between_survivors_witness() {
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .edge("a", "b", "prop", Some("ab"))
        .edge("b", "c", "prop", Some("bc"));
    let target = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .edge("b", "c", "prop", Some("bc"));
    let migration = RefMigration {
        surviving_verts: ["a", "b", "c"].into_iter().map(str::to_owned).collect(),
        ..RefMigration::default()
    };
    let plan = RestrictPlan::compile(
        &prod_schema(&source),
        &prod_schema(&target),
        &prod_migration(&migration),
    )
    .unwrap();
    assert!(!plan.preserves_tree_shape());
    let tree = chain_trees().swap_remove(2);
    let (tree_view, _) = wtype_restrict_with_plan(&prod_tree(&tree), &plan).unwrap();
    assert_eq!(
        tree_view.nodes.keys().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from([0])
    );
    assert_eq!(tree_view.arcs, []);
    let source_graph = GInstance::from_wtype(&prod_tree(&tree)).unwrap();
    let (graph_view, _) = graph_restrict_with_plan(&source_graph, &plan).unwrap();
    assert_eq!(
        graph_view.nodes().keys().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from([0, 1, 2])
    );
    assert_eq!(
        graph_view
            .edges()
            .values()
            .map(|edge| (edge.src, edge.tgt))
            .collect::<Vec<_>>(),
        vec![(1, 2)]
    );
}

fn assert_child_binding_word(word: &[ChildBindingSlot]) {
    let mut reference = RefTree {
        nodes: BTreeMap::from([(0, RefNode::new(0, "p"))]),
        arcs: Vec::new(),
        fans: Vec::new(),
        root: 0,
    };
    for (index, slot) in word.iter().enumerate() {
        let (column, value, self_loop) = match slot {
            ChildBindingSlot::SelfX => ("x", None, true),
            ChildBindingSlot::SelfY => ("y", None, true),
            ChildBindingSlot::MissingX => ("x", None, false),
            ChildBindingSlot::ZeroX => ("x", Some(0), false),
            ChildBindingSlot::OneX => ("x", Some(1), false),
            ChildBindingSlot::MissingY => ("y", None, false),
            ChildBindingSlot::ZeroY => ("y", Some(0), false),
            ChildBindingSlot::OneY => ("y", Some(1), false),
        };
        let child = if self_loop {
            0
        } else {
            u32::try_from(index + 1).unwrap()
        };
        if !self_loop {
            let node = value.map_or_else(
                || RefNode::new(child, "v"),
                |value| RefNode::new(child, "v").with_value(RefValue::Int(value)),
            );
            reference.nodes.insert(child, node);
        }
        reference
            .arcs
            .push((0, child, RefEdge::new("p", "v", "prop", Some(column))));
    }
    let production = WInstance::new(
        reference
            .nodes
            .iter()
            .map(|(id, node)| {
                let mut production = Node::new(*id, node.anchor.as_str());
                if let Some(RefPresence::Present(RefValue::Int(value))) = &node.value {
                    production.value = Some(FieldPresence::Present(Value::Int(*value)));
                }
                (*id, production)
            })
            .collect(),
        reference
            .arcs
            .iter()
            .map(|(parent, child, edge)| (*parent, *child, prod_edge(edge)))
            .collect(),
        Vec::new(),
        0,
        "p".into(),
    );
    let expected = restrict::scalar_child_bindings(&reference, 0);
    let actual: BTreeMap<String, RefValue> = collect_scalar_child_values(&production, 0)
        .into_iter()
        .map(|(column, value)| {
            let value = match value {
                Value::Int(value) => RefValue::Int(value),
                Value::List(values) => RefValue::List(
                    values
                        .into_iter()
                        .map(|value| match value {
                            Value::Int(value) => RefValue::Int(value),
                            other => panic!("unexpected bounded scalar {other:?}"),
                        })
                        .collect(),
                ),
                other => panic!("unexpected bounded binding {other:?}"),
            };
            (column, value)
        })
        .collect();
    assert_eq!(actual, expected, "{word:?}");
}

struct RepeatedChildInstances {
    tree: WInstance,
    graph: GInstance,
    table: FInstance,
    table_graph: GInstance,
}

fn shadowed_child_binding_tree(shadowed: u8, duplicate: bool) -> RefTree {
    let mut tree = RefTree {
        nodes: BTreeMap::from([(0, RefNode::new(0, "r"))]),
        arcs: Vec::new(),
        fans: Vec::new(),
        root: 0,
    };
    for (bit, column, first) in [(1, "x", 1), (2, "y", 3)] {
        if shadowed & bit != 0 {
            tree.nodes
                .get_mut(&0)
                .unwrap()
                .fields
                .insert(column.to_owned(), RefValue::Int(40 + i64::from(first)));
        }
        for slot in 0..2 {
            let id = first + slot;
            let value = if duplicate { first } else { id };
            tree.nodes.insert(
                id,
                RefNode::new(id, "v").with_value(RefValue::Int(i64::from(value))),
            );
            tree.arcs
                .push((0, id, RefEdge::new("r", "v", "prop", Some(column))));
        }
    }
    tree
}

#[test]
fn scalar_child_bindings_respect_independent_parent_field_shadows() {
    for shadowed in 0..4 {
        for duplicate in [false, true] {
            let reference = shadowed_child_binding_tree(shadowed, duplicate);
            let tree = prod_tree(&reference);
            let graph = GInstance::from_wtype(&tree).unwrap();
            let mut pinned = BTreeMap::new();
            for (bit, column, first) in [(1, "x", 1), (2, "y", 3)] {
                if shadowed & bit == 0 {
                    pinned.insert(
                        column.to_owned(),
                        RefValue::List(vec![
                            RefValue::Int(first),
                            RefValue::Int(if duplicate { first } else { first + 1 }),
                        ]),
                    );
                }
            }
            let expected = restrict::scalar_child_bindings(&reference, 0);
            assert_eq!(
                expected, pinned,
                "shadow mask {shadowed}, duplicate={duplicate}"
            );
            assert_eq!(
                ref_fields(&collect_scalar_child_values(&tree, 0)),
                expected,
                "tree child bindings: shadow mask {shadowed}, duplicate={duplicate}"
            );
            pinned.extend(reference.nodes[&0].fields.clone());
            assert_eq!(
                ref_fields(&tree.attributes(0)),
                pinned,
                "own tree fields win: shadow mask {shadowed}, duplicate={duplicate}"
            );
            assert_eq!(
                ref_fields(&graph.attributes(0)),
                pinned,
                "own graph fields win: shadow mask {shadowed}, duplicate={duplicate}"
            );
        }
    }
}

#[test]
fn graph_scalar_child_bindings_follow_positions_then_edge_ids() {
    for (positions, order) in [
        ([None, None], [0, 1]),
        ([Some(1), Some(0)], [1, 0]),
        ([Some(0), Some(0)], [0, 1]),
        ([Some(0), None], [1, 0]),
        ([None, Some(0)], [0, 1]),
        ([Some(u32::MAX), Some(0)], [1, 0]),
    ] {
        let mut instances = repeated_child_instances();
        for (id, position) in positions.into_iter().enumerate() {
            instances
                .graph
                .set_edge_position(EdgeId(u32::try_from(id).unwrap()), position)
                .unwrap();
        }
        let expected_ids = order.map(EdgeId).to_vec();
        assert_eq!(
            instances.graph.ordered_out_edges(0),
            expected_ids,
            "positions={positions:?}"
        );
        let mut reference = ref_tree(&instances.tree);
        let source_arcs = reference.arcs.clone();
        reference.arcs = order
            .map(|id| source_arcs[usize::try_from(id).unwrap()].clone())
            .to_vec();
        let expected = restrict::scalar_child_bindings(&reference, 0);
        assert_eq!(
            expected.get("x"),
            Some(&RefValue::List(
                order.map(|id| RefValue::Int(i64::from(id + 1))).to_vec()
            )),
            "reference arc order pins positional graph order: {positions:?}"
        );
        assert_eq!(
            ref_fields(&instances.graph.attributes(0)),
            expected,
            "graph child binding order: {positions:?}"
        );
    }
}

fn repeated_child_instances() -> RepeatedChildInstances {
    let repeated_edge = Edge {
        src: "r".into(),
        tgt: "v".into(),
        kind: "prop".into(),
        name: Some("x".into()),
    };
    let repeated_tree = WInstance::new(
        HashMap::from([
            (0, Node::new(0, "r")),
            (
                1,
                Node::new(1, "v").with_value(FieldPresence::Present(Value::Int(1))),
            ),
            (
                2,
                Node::new(2, "v").with_value(FieldPresence::Present(Value::Int(2))),
            ),
        ]),
        vec![(0, 1, repeated_edge.clone()), (0, 2, repeated_edge.clone())],
        Vec::new(),
        0,
        "r".into(),
    );
    let graph = GInstance::from_wtype(&repeated_tree).unwrap();
    let table = FInstance::new()
        .with_rows("r", [(RowId(0), HashMap::new())])
        .and_then(|table| {
            table.with_rows(
                "v",
                [(RowId(1), HashMap::new()), (RowId(2), HashMap::new())],
            )
        })
        .and_then(|table| {
            table.with_foreign_key(
                repeated_edge.clone(),
                [(RowId(0), RowId(1)), (RowId(0), RowId(2))],
            )
        })
        .unwrap();
    let (table_graph, _) = GInstance::from_finstance(&table).unwrap();
    RepeatedChildInstances {
        tree: repeated_tree,
        graph,
        table,
        table_graph,
    }
}

fn assert_repeated_child_attributes(instances: &RepeatedChildInstances) {
    let scalar_word = Value::List(vec![Value::Int(1), Value::Int(2)]);
    assert_eq!(
        collect_scalar_child_values(&instances.tree, 0).get("x"),
        Some(&scalar_word)
    );
    assert_eq!(instances.graph.attributes(0).get("x"), Some(&scalar_word));
    let structural_word = Value::List(Vec::new());
    assert_eq!(
        instances.table.attributes(0).get("x"),
        Some(&structural_word)
    );
    assert_eq!(
        instances.table_graph.attributes(0).get("x"),
        Some(&structural_word)
    );
}

fn assert_repeated_child_ambiguity(instances: &RepeatedChildInstances) {
    let protocol = Protocol {
        value_kinds: BTreeMap::from([(
            "int".to_owned(),
            ScalarKind::Int {
                bits: 64,
                signed: true,
            },
        )]),
        non_value_kinds: BTreeSet::from(["record".to_owned()]),
        ..Protocol::default()
    };
    let schema = SchemaBuilder::new(&protocol)
        .vertex("r", "record", None)
        .and_then(|builder| builder.vertex("v", "record", None))
        .and_then(|builder| builder.edge("r", "v", "prop", Some("x")))
        .and_then(SchemaBuilder::build)
        .unwrap();
    // The target declares the computed attribute `n` the migration writes;
    // the source has no such column for its rows to lack.
    let target = SchemaBuilder::new(&protocol)
        .vertex("r", "record", None)
        .and_then(|builder| builder.vertex("v", "record", None))
        .and_then(|builder| builder.vertex("r.n", "int", None))
        .and_then(|builder| builder.edge("r", "v", "prop", Some("x")))
        .and_then(|builder| builder.edge("r", "r.n", "prop", Some("n")))
        .and_then(SchemaBuilder::build)
        .unwrap();
    let mut migration = CompiledMigration {
        surviving_verts: schema.vertices.keys().cloned().collect(),
        surviving_edges: schema.edges.keys().cloned().collect(),
        ..CompiledMigration::default()
    };
    migration.add_computed_field(
        "r",
        "n",
        Expr::Builtin(BuiltinOp::Length, vec![Expr::Var("x".into())]),
    );
    let graph_plan = RestrictPlan::compile(&schema, &target, &migration).unwrap();
    let ambiguous = |error: &RestrictError| {
        matches!(
            error.unlocated(),
            RestrictError::AmbiguousChildField { node: 0, field } if field == "x"
        )
    };
    let error = wtype_restrict_with_plan(&instances.tree, &graph_plan).unwrap_err();
    assert!(ambiguous(&error), "{error:?}");
    let error = graph_restrict_with_plan(&instances.graph, &graph_plan).unwrap_err();
    assert!(ambiguous(&error), "{error:?}");
    let table_plan = RestrictPlan::compile_for_tables(
        &schema,
        &target,
        &migration,
        BoundaryProtocols {
            src: &protocol,
            tgt: &protocol,
        },
    )
    .unwrap();
    let error = functor_restrict_with_plan(&instances.table, &table_plan).unwrap_err();
    assert!(ambiguous(&error), "{error:?}");
    let error = graph_restrict_with_plan(&instances.table_graph, &graph_plan).unwrap_err();
    assert!(ambiguous(&error), "{error:?}");
}

#[test]
fn repeated_child_bindings_agree_and_preserve_order_and_duplicates() {
    let cases = child_binding_cases();
    for word in &cases {
        assert_child_binding_word(word);
    }
    assert_eq!(cases.len(), 585);

    let instances = repeated_child_instances();
    assert_repeated_child_attributes(&instances);
    assert_repeated_child_ambiguity(&instances);
}

fn table_protocol() -> Protocol {
    Protocol {
        value_kinds: BTreeMap::from([(
            "int".to_owned(),
            ScalarKind::Int {
                bits: 64,
                signed: true,
            },
        )]),
        non_value_kinds: BTreeSet::from(["record".to_owned()]),
        ..Protocol::default()
    }
}

fn ref_column_fate_text(fate: &RefColumnFate) -> String {
    match fate {
        RefColumnFate::Drop(column) => format!("drop:{column}"),
        RefColumnFate::Rename(source, target) => format!("rename:{source}:{target}"),
    }
}

fn prod_column_fate_text(fate: &CellFate) -> String {
    match fate {
        CellFate::Drop(column) => format!("drop:{column}"),
        CellFate::Rename(source, target) => format!("rename:{source}:{target}"),
    }
}

fn column_case_target(
    protocol: &Protocol,
    states: &[ColumnState],
) -> (
    Schema,
    RefSchema,
    CompiledMigration,
    RefMigration,
    BTreeMap<RefEdge, String>,
) {
    let mut target_builder = SchemaBuilder::new(protocol)
        .vertex("t", "record", None)
        .unwrap();
    let mut reference_target = RefSchema::default().vertex("t", "record");
    let mut migration = CompiledMigration::default();
    migration.surviving_verts.insert("t".into());
    let mut reference_migration = RefMigration {
        surviving_verts: BTreeSet::from(["t".to_owned()]),
        ..RefMigration::default()
    };
    let mut target_columns = BTreeMap::new();

    for (index, state) in states.iter().enumerate() {
        let source_name = if index == 0 { "a" } else { "b" };
        let source_vertex = format!("t.{source_name}");
        let source_edge = RefEdge::new("t", &source_vertex, "prop", Some(source_name));
        if *state == ColumnState::Drop {
            continue;
        }
        let target_name = if *state == ColumnState::Keep {
            source_name.to_owned()
        } else {
            format!("{source_name}_new")
        };
        let target_vertex = format!("t.{target_name}");
        let target_edge = RefEdge::new("t", &target_vertex, "prop", Some(&target_name));
        target_builder = target_builder
            .vertex(&target_vertex, "int", None)
            .unwrap()
            .edge("t", &target_vertex, "prop", Some(&target_name))
            .unwrap();
        reference_target = reference_target.vertex(&target_vertex, "int").edge(
            "t",
            &target_vertex,
            "prop",
            Some(&target_name),
        );
        migration
            .surviving_verts
            .insert(target_vertex.as_str().into());
        reference_migration
            .surviving_verts
            .insert(target_vertex.clone());
        target_columns.insert(target_edge.clone(), target_name);
        if *state == ColumnState::Rename {
            migration
                .vertex_remap
                .insert(source_vertex.as_str().into(), target_vertex.as_str().into());
            migration
                .edge_remap
                .insert(prod_edge(&source_edge), prod_edge(&target_edge));
            reference_migration
                .vertex_remap
                .insert(source_vertex, target_vertex);
            reference_migration
                .edge_remap
                .insert(source_edge, target_edge);
        } else {
            migration.surviving_edges.insert(prod_edge(&source_edge));
            reference_migration.surviving_edges.insert(source_edge);
        }
    }

    (
        target_builder.build().unwrap(),
        reference_target,
        migration,
        reference_migration,
        target_columns,
    )
}

fn assert_column_runtime(
    protocol: &Protocol,
    source: &Schema,
    target: &Schema,
    migration: &CompiledMigration,
    production: &RestrictPlan,
    states: [ColumnState; 2],
) {
    let source_cells = HashMap::from([
        ("a".to_owned(), Value::Int(1)),
        ("b".to_owned(), Value::Int(2)),
    ]);
    let expected_cells: HashMap<String, Value> = states
        .iter()
        .enumerate()
        .filter_map(|(index, state)| {
            if *state == ColumnState::Drop {
                return None;
            }
            let source = if index == 0 { "a" } else { "b" };
            let target = if *state == ColumnState::Rename {
                format!("{source}_new")
            } else {
                source.to_owned()
            };
            Some((target, Value::Int(i64::try_from(index + 1).unwrap())))
        })
        .collect();
    let table = FInstance::new()
        .with_rows("t", [(RowId(0), source_cells)])
        .unwrap();
    let table_plan = RestrictPlan::compile_for_tables(
        source,
        target,
        migration,
        BoundaryProtocols {
            src: protocol,
            tgt: protocol,
        },
    )
    .unwrap();
    let (table_view, _) = functor_restrict_with_plan(&table, &table_plan).unwrap();
    assert_eq!(
        table_view.row(RowId(0)),
        Some(&expected_cells),
        "{states:?}"
    );

    let (table_graph, _) = GInstance::from_finstance(&table).unwrap();
    let (graph_view, _) = graph_restrict_with_plan(&table_graph, production).unwrap();
    assert_eq!(
        graph_view.node(0).map(|node| &node.extra_fields),
        Some(&expected_cells),
        "{states:?}"
    );

    let source_edge = |target: &str, name: &str| Edge {
        src: "t".into(),
        tgt: target.into(),
        kind: "prop".into(),
        name: Some(name.into()),
    };
    let tree = WInstance::new(
        HashMap::from([
            (0, Node::new(0, "t")),
            (
                1,
                Node::new(1, "t.a").with_value(FieldPresence::Present(Value::Int(1))),
            ),
            (
                2,
                Node::new(2, "t.b").with_value(FieldPresence::Present(Value::Int(2))),
            ),
        ]),
        vec![
            (0, 1, source_edge("t.a", "a")),
            (0, 2, source_edge("t.b", "b")),
        ],
        Vec::new(),
        0,
        "t".into(),
    );
    let (tree_view, _) = wtype_restrict_with_plan(&tree, production).unwrap();
    let actual_tree_cells = collect_scalar_child_values(&tree_view, 0);
    assert_eq!(actual_tree_cells, expected_cells, "{states:?}");
}

#[test]
fn column_fates_are_derived_from_the_same_schema_plan() {
    let protocol = table_protocol();
    let source = SchemaBuilder::new(&protocol)
        .vertex("t", "record", None)
        .and_then(|builder| builder.vertex("t.a", "int", None))
        .and_then(|builder| builder.vertex("t.b", "int", None))
        .and_then(|builder| builder.edge("t", "t.a", "prop", Some("a")))
        .and_then(|builder| builder.edge("t", "t.b", "prop", Some("b")))
        .and_then(SchemaBuilder::build)
        .unwrap();
    let reference_source = RefSchema::default()
        .vertex("t", "record")
        .vertex("t.a", "int")
        .vertex("t.b", "int")
        .edge("t", "t.a", "prop", Some("a"))
        .edge("t", "t.b", "prop", Some("b"));
    let source_columns = BTreeMap::from([
        (RefEdge::new("t", "t.a", "prop", Some("a")), "a".to_owned()),
        (RefEdge::new("t", "t.b", "prop", Some("b")), "b".to_owned()),
    ]);
    let cases = column_fate_cases();
    for states in &cases {
        let (target, reference_target, migration, reference_migration, target_columns) =
            column_case_target(&protocol, states);
        let production = RestrictPlan::compile_with_protocols(
            &source,
            &target,
            &migration,
            BoundaryProtocols {
                src: &protocol,
                tgt: &protocol,
            },
        )
        .unwrap();
        let reference_plan =
            restrict::compile(&reference_source, &reference_target, &reference_migration).unwrap();
        let expected = restrict::column_fates(
            &reference_plan,
            &reference_migration,
            &source_columns,
            &target_columns,
        );
        let expected = expected
            .get("t")
            .into_iter()
            .flatten()
            .map(ref_column_fate_text)
            .collect::<Vec<_>>();
        let actual = production
            .boundary
            .as_ref()
            .and_then(|boundary| boundary.cells.as_ref())
            .and_then(|cells| cells.fates.get("t"))
            .into_iter()
            .flatten()
            .map(prod_column_fate_text)
            .collect::<Vec<_>>();
        assert_eq!(actual, expected, "{states:?}");
        assert_column_runtime(
            &protocol,
            &source,
            &target,
            &migration,
            &production,
            *states,
        );
    }
    assert_eq!(cases.len(), 9);
}

fn reference_tree_for_case(case: &TreeRestrictCase) -> RefTree {
    let root = match case.floor {
        TreeFloorCase::Gapped => 2,
        _ => 0,
    };
    let mut ids = match case.floor {
        TreeFloorCase::Compact => (1..=case.routes.len())
            .map(|id| u32::try_from(id).unwrap())
            .collect::<Vec<_>>(),
        TreeFloorCase::Gapped => (0..case.routes.len())
            .map(|index| 10 + u32::try_from(index).unwrap() * 3)
            .collect(),
        TreeFloorCase::LastFree | TreeFloorCase::Saturated | TreeFloorCase::AlreadyMax => (1
            ..=case.routes.len())
            .map(|id| u32::try_from(id).unwrap())
            .collect(),
    };
    match case.floor {
        TreeFloorCase::LastFree => *ids.last_mut().unwrap() = u32::MAX - 2,
        TreeFloorCase::Saturated => *ids.last_mut().unwrap() = u32::MAX - 1,
        TreeFloorCase::AlreadyMax => *ids.last_mut().unwrap() = u32::MAX,
        TreeFloorCase::Compact | TreeFloorCase::Gapped => {}
    }
    let mut tree = RefTree {
        nodes: BTreeMap::from([(root, RefNode::new(root, "a"))]),
        arcs: Vec::new(),
        fans: Vec::new(),
        root,
    };
    for (&id, route) in ids.iter().zip(&case.routes) {
        let (anchor, edge) = match route {
            TreeRoute::Keep => ("d", RefEdge::new("a", "d", "prop", Some("keep"))),
            TreeRoute::Expand => ("c", RefEdge::new("a", "c", "prop", Some("expand"))),
        };
        tree.nodes.insert(id, RefNode::new(id, anchor));
        tree.arcs.push((root, id, edge));
    }
    tree
}

fn tree_case_is_success(
    case: &TreeRestrictCase,
    reference_lens: &RefGraphLens<'_>,
    production_plan: &RestrictPlan,
) -> bool {
    let reference = reference_tree_for_case(case);
    let production = prod_tree(&reference);
    let expected = reference_tree_get(reference_lens, &reference)
        .expect("the bounded source stays in the tree-get shape domain");
    let actual = wtype_restrict_with_plan(&production, production_plan);
    match (expected, actual) {
        (Ok((view, complement, _)), Ok((actual_view, synthesis))) => {
            assert_eq!(ref_tree(&actual_view), view, "{case:?}");
            assert_tree_view_is_graph_view(&production, &actual_view, production_plan);
            assert_eq!(synthesis.id_floor, complement.floor.0, "{case:?}");
            assert_eq!(
                synthesis
                    .synthesized_keys
                    .iter()
                    .map(|(id, key)| (*id, ref_synth_key(key)))
                    .collect::<BTreeMap<_, _>>(),
                complement.synthesized_nodes,
                "{case:?}"
            );
            true
        }
        (
            Err(RefRestrictError::At {
                error: RefEngineError::IdsExhausted { nodes: true },
                ..
            }),
            Err(RestrictError::IdsExhausted {
                kind: panproto_inst::segment::IdKind::Node,
            }),
        ) => false,
        (expected, actual) => {
            panic!("tree engines disagree for {case:?}: {expected:?} / {actual:?}")
        }
    }
}

/// The tree engine's view equals the graph engine's view of the tree's graph
/// form, read back as a tree from the same root; and re-encoding the tree view
/// as a graph and reading it back keeps every node and the sibling sequence.
fn assert_tree_view_is_graph_view(source: &WInstance, tree_view: &WInstance, plan: &RestrictPlan) {
    assert!(plan.preserves_tree_shape());
    let source_graph = GInstance::from_wtype(source).unwrap();
    let (graph_view, _) = graph_restrict_with_plan(&source_graph, plan).unwrap();
    let read = graph_view.to_wtype(tree_view.root).unwrap();
    assert_eq!(
        ref_tree(&read),
        ref_tree(tree_view),
        "graph view read as a tree"
    );
    let reencoded = GInstance::from_wtype(tree_view)
        .unwrap()
        .to_wtype(tree_view.root)
        .unwrap();
    assert_eq!(
        ref_tree(&reencoded),
        ref_tree(tree_view),
        "tree view re-encoded"
    );
}

fn assert_keep_before_synthesis(reference_lens: &RefGraphLens<'_>, production_plan: &RestrictPlan) {
    let order_witness = RefTree {
        nodes: BTreeMap::from([
            (0, RefNode::new(0, "a")),
            (1, RefNode::new(1, "c")),
            (2, RefNode::new(2, "d")),
        ]),
        arcs: vec![
            (0, 1, RefEdge::new("a", "c", "prop", Some("expand"))),
            (0, 2, RefEdge::new("a", "d", "prop", Some("keep"))),
        ],
        fans: Vec::new(),
        root: 0,
    };
    let production_witness = WInstance::new(
        order_witness
            .nodes
            .values()
            .map(|node| (node.id, prod_node(node)))
            .collect(),
        order_witness
            .arcs
            .iter()
            .map(|(parent, child, edge)| (*parent, *child, prod_edge(edge)))
            .collect(),
        Vec::new(),
        0,
        "a".into(),
    );
    let (expected_order, _, _) = reference_tree_get(reference_lens, &order_witness)
        .expect("valid order witness")
        .expect("reference order witness restricts");
    let (actual_order, _) = wtype_restrict_with_plan(&production_witness, production_plan).unwrap();
    assert_eq!(ref_tree(&actual_order), expected_order);
    assert_eq!(
        actual_order
            .arcs
            .iter()
            .filter(|(parent, _, _)| *parent == 0)
            .map(|(_, child, _)| *child)
            .collect::<Vec<_>>(),
        vec![2, 3],
        "kept siblings precede synthesized siblings, which follow SynthKey order"
    );
    assert_tree_view_is_graph_view(&production_witness, &actual_order, production_plan);
}

/// The schemas, migration and tree of the fan-floor carrier: a fan on
/// `a` labelling `d`, and an expansion of `a -> c` through `b`.
fn fan_floor_fixture() -> (RefSchema, RefSchema, RefMigration, RefTree) {
    let hyper = RefHyperEdge {
        kind: "fan".to_owned(),
        signature: BTreeMap::from([
            ("l".to_owned(), "d".to_owned()),
            ("p".to_owned(), "a".to_owned()),
        ]),
        parent_label: "p".to_owned(),
    };
    let mut source = RefSchema::default()
        .vertex("a", "record")
        .vertex("c", "record")
        .vertex("d", "record")
        .edge("a", "d", "prop", Some("keep"))
        .edge("a", "c", "prop", Some("expand"));
    source.hyper_edges.insert("h".to_owned(), hyper.clone());
    let mut target = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .vertex("d", "record")
        .edge("a", "d", "prop", Some("keep"))
        .edge("a", "b", "prop", Some("ab"))
        .edge("b", "c", "prop", Some("bc"));
    target.hyper_edges.insert("h".to_owned(), hyper);
    let mut migration = RefMigration {
        surviving_verts: ["a", "c", "d"].into_iter().map(str::to_owned).collect(),
        ..RefMigration::default()
    };
    migration
        .expansion_path
        .insert(("a".to_owned(), "c".to_owned()), vec!["b".to_owned()]);
    let tree = RefTree {
        nodes: BTreeMap::from([
            (0, RefNode::new(0, "a")),
            (1, RefNode::new(1, "c")),
            (2, RefNode::new(2, "d")),
        ]),
        arcs: vec![
            (0, 1, RefEdge::new("a", "c", "prop", Some("expand"))),
            (0, 2, RefEdge::new("a", "d", "prop", Some("keep"))),
        ],
        fans: vec![RefFan {
            parent: 0,
            hyper_edge: "h".to_owned(),
            children: BTreeMap::from([("l".to_owned(), 2)]),
        }],
        root: 0,
    };
    (source, target, migration, tree)
}

/// A source with a fan plus an expansion: the fan node of the tree's graph
/// form takes the first free node id, so the tree floor counts it and the
/// expansion's synthesized node is allocated above it, in tree and graph get.
fn fan_carrier_counts_toward_the_tree_floor() {
    let (source, target, migration, tree) = fan_floor_fixture();
    let production_source_schema = prod_schema(&source);
    let production_plan = RestrictPlan::compile(
        &production_source_schema,
        &prod_schema(&target),
        &prod_migration(&migration),
    )
    .unwrap();
    let reference_plan = restrict::compile(&source, &target, &migration).unwrap();
    let semantics = BTreeMap::new();
    let reference_lens = RefGraphLens::new(
        &source,
        &target,
        &migration,
        &reference_plan,
        &semantics,
        &NoValueLayer,
    )
    .unwrap();
    let (expected_view, expected_complement, _) = reference_tree_get(&reference_lens, &tree)
        .expect("valid fan source")
        .expect("reference fan source restricts");
    let production_source = prod_tree(&tree);
    let (view, synthesis) = wtype_restrict_with_plan(&production_source, &production_plan).unwrap();
    assert_eq!(ref_tree(&view), expected_view);
    assert_eq!(view.fans.len(), 1, "the fan survives");
    assert_eq!(expected_complement.floor.0, 4, "nodes 0..=2 and fan node 3");
    assert_eq!(synthesis.id_floor, expected_complement.floor.0);
    let keys = synthesis
        .synthesized_keys
        .iter()
        .map(|(id, key)| (*id, ref_synth_key(key)))
        .collect::<BTreeMap<_, _>>();
    assert_eq!(keys, expected_complement.synthesized_nodes);
    assert_eq!(keys.keys().copied().collect::<Vec<_>>(), vec![4]);
    let (source_graph, _) =
        GInstance::from_wtype_embedded(&production_source, Some(&production_source_schema))
            .unwrap();
    assert!(source_graph.nodes().contains_key(&3), "fan node 3");
    let (expected_graph, expected_graph_complement) = restrict::get(
        &source,
        &target,
        &migration,
        &NoValueLayer,
        &ref_graph(&source_graph),
    )
    .expect("reference graph get with a fan");
    let (graph_view, graph_complement) =
        graph_restrict_with_plan(&source_graph, &production_plan).unwrap();
    assert_eq!(ref_graph(&graph_view), expected_graph);
    assert_eq!(ref_complement(&graph_complement), expected_graph_complement);
    assert_eq!(graph_complement.id_floor.node, synthesis.id_floor);
    assert_eq!(
        graph_complement
            .synthesized_nodes
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        vec![4]
    );
}

#[test]
fn tree_get_uses_the_graph_plan_keys_floor_and_sibling_order() {
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .vertex("d", "record")
        .edge("a", "d", "prop", Some("keep"))
        .edge("a", "c", "prop", Some("expand"));
    let target = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .vertex("d", "record")
        .edge("a", "d", "prop", Some("keep"))
        .edge("a", "b", "prop", Some("ab"))
        .edge("b", "c", "prop", Some("bc"));
    let mut migration = RefMigration {
        surviving_verts: ["a", "c", "d"].into_iter().map(str::to_owned).collect(),
        ..RefMigration::default()
    };
    migration
        .expansion_path
        .insert(("a".to_owned(), "c".to_owned()), vec!["b".to_owned()]);
    let production_schema = prod_schema(&source);
    let production_target = prod_schema(&target);
    let production_migration = prod_migration(&migration);
    let production_plan = RestrictPlan::compile(
        &production_schema,
        &production_target,
        &production_migration,
    )
    .unwrap();
    let reference_plan = restrict::compile(&source, &target, &migration).unwrap();
    let semantics = BTreeMap::new();
    let reference_lens = RefGraphLens::new(
        &source,
        &target,
        &migration,
        &reference_plan,
        &semantics,
        &NoValueLayer,
    )
    .unwrap();
    let cases = tree_restrict_cases();
    let mut successful = 0usize;
    let mut exhausted = 0usize;
    for case in &cases {
        if tree_case_is_success(case, &reference_lens, &production_plan) {
            successful += 1;
        } else {
            exhausted += 1;
        }
    }
    assert_eq!(cases.len(), 70);
    assert_eq!(successful, 43);
    assert_eq!(exhausted, 27);
    assert_keep_before_synthesis(&reference_lens, &production_plan);
    fan_carrier_counts_toward_the_tree_floor();
    drop_and_unresolved_fates_run_through_graph_and_tree_engines();
    drop_between_survivors_witness();
    assert_eq!(drop_between_survivors_relates_tree_and_graph_views(), 8);
}

#[test]
fn reference_restore_vocabulary_covers_tree_put_domain_refusals() {
    assert_ne!(
        std::mem::discriminant(&restrict::PutFieldRefusal::TransformNotInvertible {
            field: "x".to_owned(),
        }),
        std::mem::discriminant(&restrict::PutFieldRefusal::DerivedCellEdited {
            field: "x".to_owned(),
        })
    );
    assert!(matches!(
        restrict::PredicateRefusal::AmbiguousChildField {
            field: "x".to_owned()
        },
        restrict::PredicateRefusal::AmbiguousChildField { .. }
    ));
}

/// A replaced endpoint also needs its synthesized incident edge replaced.
#[test]
fn translated_replacement_closes_over_incident_contraction_edges() {
    use panproto_reference::edit::{GElem, GPayload, GraphDelta, apply, get_edit};
    let source_schema = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .edge("a", "b", "e", None)
        .edge("b", "c", "e", None);
    let target_schema = RefSchema::default()
        .vertex("a", "record")
        .vertex("c", "record")
        .edge("a", "c", "e", None);
    let migration = RefMigration {
        surviving_verts: BTreeSet::from(["a".to_owned(), "c".to_owned()]),
        ..RefMigration::default()
    };
    let source = RefGraph {
        nodes: BTreeMap::from([
            (0, RefNode::new(0, "a")),
            (1, RefNode::new(1, "b")),
            (2, RefNode::new(2, "c")),
        ]),
        edges: BTreeMap::from([
            (
                0,
                RefGEdge {
                    src: 0,
                    tgt: 1,
                    label: RefEdge::new("a", "b", "e", None),
                    position: None,
                },
            ),
            (
                1,
                RefGEdge {
                    src: 1,
                    tgt: 2,
                    label: RefEdge::new("b", "c", "e", None),
                    position: None,
                },
            ),
        ]),
    };
    let get = move |graph: &RefGraph| {
        restrict::get(
            &source_schema,
            &target_schema,
            &migration,
            &NoValueLayer,
            graph,
        )
    };
    let (view, _) = get(&source).unwrap();
    assert_eq!(view.edges.keys().copied().collect::<Vec<_>>(), vec![2]);
    let replaced = BTreeMap::from([
        (GElem::Node(0), GPayload::Node(source.nodes[&0].clone())),
        (GElem::Edge(0), GPayload::Edge(source.edges[&0].clone())),
    ]);
    let input = GraphDelta {
        del: replaced.clone(),
        add: replaced,
        attrs: BTreeMap::new(),
    };
    assert_eq!(apply(&input, &source).unwrap(), source);
    let translated = get_edit(&get, &source, &input).unwrap();
    assert_eq!(
        apply(&translated.delta, &view).unwrap(),
        view,
        "the translated replacement must apply to the contraction view"
    );
    assert_eq!(
        translated.delta.del.keys().cloned().collect::<Vec<_>>(),
        vec![GElem::Node(0), GElem::Edge(2)]
    );
    assert_eq!(translated.delta.del, translated.delta.add);
    assert_eq!(
        translated.delta.compose(&GraphDelta::identity()).unwrap(),
        translated.delta
    );
    assert_eq!(
        GraphDelta::identity().compose(&translated.delta).unwrap(),
        translated.delta
    );
    let identity = get_edit(&get, &source, &GraphDelta::identity()).unwrap();
    assert_eq!(identity.delta, GraphDelta::identity());
}

struct VisibleFieldLayer;
impl restrict::ValueLayer for VisibleFieldLayer {
    fn canonical_semantics(&self) -> restrict::ValueLayerSemantics {
        restrict::ValueLayerSemantics {
            domain: "visible-bool",
            version: 1,
            canonical_payload: vec![],
        }
    }
    fn survives(&self, _: &RefGraph, node: &RefNode) -> Result<bool, restrict::PredicateRefusal> {
        Ok(node.fields.get("visible") == Some(&RefValue::Bool(true)))
    }
    fn transform(
        &self,
        graph: &RefGraph,
        node: &RefNode,
    ) -> Result<(BTreeMap<String, RefValue>, Option<RefPresence>), restrict::LayerRefusal> {
        NoValueLayer.transform(graph, node)
    }
    fn restore(
        &self,
        view: &RefNode,
        fields: Option<&BTreeMap<String, RefValue>>,
        value: Option<&Option<RefPresence>>,
    ) -> Result<(BTreeMap<String, RefValue>, Option<RefPresence>), restrict::PutFieldRefusal> {
        NoValueLayer.restore(view, fields, value)
    }
}

/// The reference restrict domain admits the same two-attribute survival loop.
#[test]
fn reference_survival_loop_is_a_replacement_after_translation() {
    use panproto_reference::edit::{self, GElem, GraphDelta};
    let schema = RefSchema::default()
        .vertex("r", "record")
        .vertex("a", "record")
        .edge("r", "a", "prop", Some("a"));
    let migration = RefMigration {
        surviving_verts: BTreeSet::from(["r".to_owned(), "a".to_owned()]),
        surviving_edges: schema.edges.clone(),
        conditional: BTreeSet::from(["a".to_owned()]),
        ..RefMigration::default()
    };
    let mut leaf = RefNode::new(1, "a");
    leaf.fields
        .insert("visible".to_owned(), RefValue::Bool(true));
    let before = RefGraph {
        nodes: BTreeMap::from([(0, RefNode::new(0, "r")), (1, leaf)]),
        edges: BTreeMap::from([(
            0,
            RefGEdge {
                src: 0,
                tgt: 1,
                label: RefEdge::new("r", "a", "prop", Some("a")),
                position: None,
            },
        )]),
    };
    let mut middle = before.clone();
    middle
        .nodes
        .get_mut(&1)
        .unwrap()
        .fields
        .insert("visible".to_owned(), RefValue::Bool(false));
    let down = edit::diff(&before, &middle);
    let up = edit::diff(&middle, &before);
    assert_eq!(down.compose(&up).unwrap(), GraphDelta::identity());
    let plan = restrict::compile(&schema, &schema, &migration).unwrap();
    let layer = VisibleFieldLayer;
    let lens = RefGraphLens::new(
        &schema,
        &schema,
        &migration,
        &plan,
        &BTreeMap::new(),
        &layer,
    )
    .unwrap();
    for state in [&before, &middle] {
        let (view, complement) = lens.get(state).unwrap();
        assert_eq!(lens.put(&view, &complement).unwrap(), *state);
    }
    let closure_schema = schema.clone();
    let closure_migration = migration.clone();
    let get = move |state: &RefGraph| {
        restrict::get(
            &closure_schema,
            &closure_schema,
            &closure_migration,
            &VisibleFieldLayer,
            state,
        )
    };
    let first = edit::get_edit(&get, &before, &down).unwrap();
    let second = edit::get_edit(&get, &middle, &up).unwrap();
    let sequential = first.delta.compose(&second.delta).unwrap();
    let direct = edit::get_edit(&get, &before, &GraphDelta::identity()).unwrap();
    assert!(sequential.del.contains_key(&GElem::Node(1)));
    assert!(sequential.add.contains_key(&GElem::Node(1)));
    assert_eq!(direct.delta, GraphDelta::identity());
    assert_ne!(sequential, direct.delta);
    let (view, _) = get(&before).unwrap();
    assert_eq!(edit::apply(&sequential, &view).unwrap(), view);
}

/// The existing common-image domain excludes merged named tree attributes.
/// Graph/table placement remains defined, while the tree reports the exact boundary refusal.
#[test]
fn column_fate_many_to_one_is_outside_the_common_tree_image() {
    let protocol = table_protocol();
    let source = SchemaBuilder::new(&protocol)
        .vertex("t", "record", None)
        .and_then(|b| b.vertex("t.a", "int", None))
        .and_then(|b| b.vertex("t.b", "int", None))
        .and_then(|b| b.edge("t", "t.a", "prop", Some("a")))
        .and_then(|b| b.edge("t", "t.b", "prop", Some("b")))
        .and_then(SchemaBuilder::build)
        .unwrap();
    let (target, _, mut migration, _, _) =
        column_case_target(&protocol, &[ColumnState::Rename, ColumnState::Drop]);
    let edge = |target: &str, name: &str| Edge {
        src: "t".into(),
        tgt: target.into(),
        kind: "prop".into(),
        name: Some(name.into()),
    };
    migration
        .vertex_remap
        .insert("t.b".into(), "t.a_new".into());
    migration
        .edge_remap
        .insert(edge("t.b", "b"), edge("t.a_new", "a_new"));
    let protocols = BoundaryProtocols {
        src: &protocol,
        tgt: &protocol,
    };
    let plan =
        RestrictPlan::compile_with_protocols(&source, &target, &migration, protocols).unwrap();
    let table_plan =
        RestrictPlan::compile_for_tables(&source, &target, &migration, protocols).unwrap();
    let target_edge = edge("t.a_new", "a_new");
    let expected_fates = vec![
        CellFate::Rename("a".to_owned(), "a_new".to_owned()),
        CellFate::Rename("b".to_owned(), "a_new".to_owned()),
    ];
    for compiled in [&plan, &table_plan] {
        for (vertex, column) in [("t.a", "a"), ("t.b", "b")] {
            assert_eq!(
                compiled.edge_image.fate(&edge(vertex, column)),
                Some(&EdgeFate::Keep(target_edge.clone())),
            );
        }
        assert_eq!(
            compiled
                .boundary
                .as_ref()
                .and_then(|b| b.cells.as_ref())
                .and_then(|cells| cells.fates.get("t")),
            Some(&expected_fates),
        );
    }
    let table = FInstance::new()
        .with_rows(
            "t",
            [(
                RowId(0),
                HashMap::from([
                    ("a".to_owned(), Value::Int(1)),
                    ("b".to_owned(), Value::Int(2)),
                ]),
            )],
        )
        .unwrap();
    let (table_view, _) = functor_restrict_with_plan(&table, &table_plan).unwrap();
    let expected = HashMap::from([("a_new".to_owned(), Value::Int(2))]);
    assert_eq!(table_view.row(RowId(0)), Some(&expected));
    let (graph, _) = GInstance::from_finstance(&table).unwrap();
    let (graph_view, _) = graph_restrict_with_plan(&graph, &plan).unwrap();
    assert_eq!(graph_view.node(0).map(|n| &n.extra_fields), Some(&expected));
    let tree = WInstance::new(
        HashMap::from([
            (0, Node::new(0, "t")),
            (
                1,
                Node::new(1, "t.a").with_value(FieldPresence::Present(Value::Int(1))),
            ),
            (
                2,
                Node::new(2, "t.b").with_value(FieldPresence::Present(Value::Int(2))),
            ),
        ]),
        vec![(0, 1, edge("t.a", "a")), (0, 2, edge("t.b", "b"))],
        Vec::new(),
        0,
        "t".into(),
    );
    let error = wtype_restrict_with_plan(&tree, &plan).unwrap_err();
    assert!(
        matches!(
            error.unlocated(),
            RestrictError::MultipleArcsOnSingleValuedEdge { parent: 0, edge: found, count: 2 }
                if found.as_ref() == &target_edge
        ),
        "the documented tree boundary must name the merged edge and both arcs: {error:?}"
    );
}

fn generated_structural_plan_agrees(source: &RefSchema, migration: &RefMigration) {
    let production_schema = prod_schema(source);
    let production_migration = prod_migration(migration);
    let reference_image = restrict::edge_image(source, source, migration).unwrap();
    let production_image = EdgeImage::compile(
        &production_schema,
        &production_schema,
        &production_migration,
    )
    .unwrap();
    assert_eq!(reference_image.len(), production_image.fates.len());
    for (edge, expected) in &reference_image {
        let actual = production_image
            .fate(&prod_edge(edge))
            .expect("total production edge image");
        let expected = ref_fate_without_hop(expected);
        let actual = prod_fate(actual);
        assert_eq!(actual, expected, "edge {edge:?} under {migration:?}");
    }

    let optimized = restrict::contraction_plan(source, source, migration).unwrap();
    let walked = restrict::contraction_plan_by_walks(source, source, migration);
    assert_eq!(optimized, walked, "walk oracle under {migration:?}");
    let production = ContractionPlan::compile(
        &production_schema,
        &production_schema,
        &production_migration,
    )
    .unwrap();
    assert_eq!(optimized.len(), production.pairs.len());
    for (key, expected) in &optimized {
        let actual = production
            .pairs
            .get(&(key.0.as_str().into(), key.1.as_str().into()))
            .expect("same pair domain");
        assert_eq!(
            actual.target,
            (
                expected.target.0.as_str().into(),
                expected.target.1.as_str().into()
            )
        );
        assert_eq!(
            actual.region.iter().map(ref_edge).collect::<BTreeSet<_>>(),
            expected.region
        );
        assert_eq!(actual.bounded, expected.bounded);
        assert_eq!(
            prod_resolution(&actual.resolution),
            ref_resolution(&expected.resolution)
        );
    }
}

fn generated_graph_restriction_agrees(
    source: &RefSchema,
    migration: &RefMigration,
    graph: &RefGraph,
) {
    let production_schema = prod_schema(source);
    let production_migration = prod_migration(migration);
    let production_plan = RestrictPlan::compile(
        &production_schema,
        &production_schema,
        &production_migration,
    )
    .unwrap();
    let reference = restrict::get(source, source, migration, &NoValueLayer, graph);
    let production = graph_restrict_with_plan(&prod_graph(graph), &production_plan);
    match (reference, production) {
        (Ok((reference_view, reference_complement)), Ok((view, complement))) => {
            assert_eq!(
                ref_graph(&view),
                reference_view,
                "{graph:?} under {migration:?}"
            );
            assert_eq!(
                ref_complement(&complement),
                reference_complement,
                "complement for {graph:?} under {migration:?}"
            );
            for (id, node) in &reference_view.nodes {
                if let Some(original) = graph.nodes.get(id) {
                    assert_eq!(
                        (&node.value, &node.fields, &node.annotations),
                        (&original.value, &original.fields, &original.annotations),
                        "a kept node keeps its payload without a value program"
                    );
                }
            }
            let surviving = reference_view.nodes.keys().copied().collect();
            let walked = restrict::realized_pairs_by_walks(graph, &surviving);
            let synthesized: BTreeSet<(u32, u32)> = reference_complement
                .synthesized_edges
                .values()
                .filter_map(|key| match key {
                    RefSynthKey::Contract { src, tgt, .. }
                    | RefSynthKey::ContractExpand { src, tgt, .. } => Some((*src, *tgt)),
                    RefSynthKey::Expand { .. } => None,
                })
                .collect();
            assert_eq!(synthesized, walked, "realized pair census for {graph:?}");
        }
        (Err(reference), Err(production)) => assert_eq!(
            production_error(&production),
            reference_error(&reference),
            "refusal for {graph:?} under {migration:?}"
        ),
        (reference, production) => panic!(
            "engines disagree for {graph:?} under {migration:?}: {reference:?} / {production:?}"
        ),
    }
}

fn generated_column_fates_agree(states: [ColumnState; 2]) {
    let protocol = table_protocol();
    let source = SchemaBuilder::new(&protocol)
        .vertex("t", "record", None)
        .and_then(|builder| builder.vertex("t.a", "int", None))
        .and_then(|builder| builder.vertex("t.b", "int", None))
        .and_then(|builder| builder.edge("t", "t.a", "prop", Some("a")))
        .and_then(|builder| builder.edge("t", "t.b", "prop", Some("b")))
        .and_then(SchemaBuilder::build)
        .unwrap();
    let reference_source = RefSchema::default()
        .vertex("t", "record")
        .vertex("t.a", "int")
        .vertex("t.b", "int")
        .edge("t", "t.a", "prop", Some("a"))
        .edge("t", "t.b", "prop", Some("b"));
    let source_columns = BTreeMap::from([
        (RefEdge::new("t", "t.a", "prop", Some("a")), "a".to_owned()),
        (RefEdge::new("t", "t.b", "prop", Some("b")), "b".to_owned()),
    ]);
    let (target, reference_target, migration, reference_migration, target_columns) =
        column_case_target(&protocol, &states);
    let production = RestrictPlan::compile_with_protocols(
        &source,
        &target,
        &migration,
        BoundaryProtocols {
            src: &protocol,
            tgt: &protocol,
        },
    )
    .unwrap();
    let reference_plan =
        restrict::compile(&reference_source, &reference_target, &reference_migration).unwrap();
    let expected = restrict::column_fates(
        &reference_plan,
        &reference_migration,
        &source_columns,
        &target_columns,
    );
    let expected = expected
        .get("t")
        .into_iter()
        .flatten()
        .map(ref_column_fate_text)
        .collect::<Vec<_>>();
    let actual = production
        .boundary
        .as_ref()
        .and_then(|boundary| boundary.cells.as_ref())
        .and_then(|cells| cells.fates.get("t"))
        .into_iter()
        .flatten()
        .map(prod_column_fate_text)
        .collect::<Vec<_>>();
    assert_eq!(actual, expected, "{states:?}");
    assert_column_runtime(&protocol, &source, &target, &migration, &production, states);
}

fn generated_tree_restriction_agrees(case: &TreeRestrictCase) {
    let source = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .vertex("d", "record")
        .edge("a", "d", "prop", Some("keep"))
        .edge("a", "c", "prop", Some("expand"));
    let target = RefSchema::default()
        .vertex("a", "record")
        .vertex("b", "record")
        .vertex("c", "record")
        .vertex("d", "record")
        .edge("a", "d", "prop", Some("keep"))
        .edge("a", "b", "prop", Some("ab"))
        .edge("b", "c", "prop", Some("bc"));
    let mut migration = RefMigration {
        surviving_verts: ["a", "c", "d"].into_iter().map(str::to_owned).collect(),
        ..RefMigration::default()
    };
    migration
        .expansion_path
        .insert(("a".to_owned(), "c".to_owned()), vec!["b".to_owned()]);
    let production_schema = prod_schema(&source);
    let production_target = prod_schema(&target);
    let production_migration = prod_migration(&migration);
    let production_plan = RestrictPlan::compile(
        &production_schema,
        &production_target,
        &production_migration,
    )
    .unwrap();
    let reference_plan = restrict::compile(&source, &target, &migration).unwrap();
    let semantics = BTreeMap::new();
    let reference_lens = RefGraphLens::new(
        &source,
        &target,
        &migration,
        &reference_plan,
        &semantics,
        &NoValueLayer,
    )
    .unwrap();
    tree_case_is_success(case, &reference_lens, &production_plan);
}

proptest::proptest! {
    #![proptest_config(proptest::test_runner::Config::default())]

    /// Schemas and survival classes are independently sampled; edge presence,
    /// node fields and annotations are generated before either engine runs.
    #[test]
    fn randomized_restriction_plan_and_graph_differential(
        schema_index in 0_usize..57,
        classification in 0_usize..27,
        edge_bits in proptest::prelude::any::<u8>(),
        payloads in proptest::prelude::any::<[i64;3]>(),
    ) {
        let source = &release_schemas()[schema_index];
        let migration = &survival_classifications(source)[classification];
        generated_structural_plan_agrees(source, migration);
        let mut graph = RefGraph::default();
        for (index,anchor) in ["a","b","c"].iter().enumerate() {
            let id = u32::try_from(index).unwrap();
            let mut node = RefNode::new(id,anchor);
            node.fields.insert("payload".into(),RefValue::Int(payloads[index]));
            node.annotations.insert("annotation".into(),RefValue::Int(payloads[index]));
            graph.nodes.insert(id,node);
        }
        for (index,edge) in source.edges.iter().enumerate() {
            if edge_bits & (1_u8 << index) != 0 {
                let node = |anchor: &str| u32::try_from(["a","b","c"].iter().position(|candidate| *candidate==anchor).unwrap()).unwrap();
                graph.edges.insert(u32::try_from(index).unwrap(),RefGEdge { src:node(&edge.src),tgt:node(&edge.tgt),label:edge.clone(),position:Some(u32::try_from(index).unwrap()) });
            }
        }
        generated_graph_restriction_agrees(source,migration,&graph);
    }

    #[test]
    fn randomized_pair_resolution_differential(
        direct in 0_usize..5, first in 0_usize..5, second in 0_usize..5, expansion in 0_usize..3,
    ) {
        let case = PairResolutionCase { direct:PairState::ALL[direct], first:PairState::ALL[first], second:PairState::ALL[second], expansion:[ExpansionState::Absent,ExpansionState::Empty,ExpansionState::ViaC][expansion] };
        let (target,migration)=resolution_case(case);
        let expected=restrict::resolve_pair(&target,&migration,"a","b");
        let actual=resolve_pair(&prod_schema(&target),&prod_migration(&migration),&"a".into(),&"b".into());
        assert_eq!(prod_resolution(&actual),ref_resolution(&expected));
        if let RefPairResolution::Unresolved(source,target_anchor,_) = expected {
            let actual=panproto_inst::contraction_plan::failing_hop(&prod_schema(&target),&prod_migration(&migration),&"a".into(),&"b".into());
            assert_eq!((actual.0.to_string(),actual.1.to_string()),(source,target_anchor));
        }
    }

    #[test]
    fn randomized_column_fate_differential(left in 0_usize..3,right in 0_usize..3) {
        let states=[ColumnState::Drop,ColumnState::Keep,ColumnState::Rename];
        generated_column_fates_agree([states[left],states[right]]);
    }

    #[test]
    fn randomized_ordered_child_binding_differential(word in proptest::collection::vec(0_usize..8,0..9)) {
        let slots=[ChildBindingSlot::SelfX,ChildBindingSlot::SelfY,ChildBindingSlot::MissingX,ChildBindingSlot::ZeroX,ChildBindingSlot::OneX,ChildBindingSlot::MissingY,ChildBindingSlot::ZeroY,ChildBindingSlot::OneY];
        let word:Vec<_>=word.into_iter().map(|index|slots[index]).collect();
        assert_child_binding_word(&word);
    }

    #[test]
    fn randomized_tree_restriction_differential(routes in proptest::collection::vec(proptest::prelude::any::<bool>(),1..7),floor in 0_usize..5) {
        let case=TreeRestrictCase { routes:routes.into_iter().map(|expand|if expand {TreeRoute::Expand} else {TreeRoute::Keep}).collect(),floor:[TreeFloorCase::Compact,TreeFloorCase::Gapped,TreeFloorCase::LastFree,TreeFloorCase::Saturated,TreeFloorCase::AlreadyMax][floor] };
        generated_tree_restriction_agrees(&case);
    }
}
