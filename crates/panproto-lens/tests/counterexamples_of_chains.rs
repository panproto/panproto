#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Chains of lens steps that once had another get than their steps in sequence,
//! or a step that reached outside its scope. Each chain either has the get of
//! its steps in sequence, or is refused as one lens.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use panproto_gat::{EnrichmentKind, LayoutPolicySpec, Name, TheoryMorphism, TheoryTransform};
use panproto_inst::value::FieldPresence;
use panproto_inst::{Node, Value, WInstance};
use panproto_lens::protolens::{combinators, elementary};
use panproto_lens::{EditLens, Lens, ProtolensChain, get, put};
use panproto_schema::{Edge, Protocol, Schema, SchemaBuilder};

type E<'a> = (&'a str, &'a str, &'a str, Option<&'a str>);

fn schema(vertices: &[(&str, &str)], edges: &[E<'_>]) -> Schema {
    let protocol = Protocol::default();
    let mut builder = SchemaBuilder::new(&protocol);
    for (id, kind) in vertices {
        builder = builder.vertex(id, kind, None).unwrap();
    }
    for (src, tgt, kind, name) in edges {
        builder = builder.edge(src, tgt, kind, *name).unwrap();
    }
    builder.build().unwrap()
}

fn edge((src, tgt, kind, name): E<'_>) -> Edge {
    Edge {
        src: src.into(),
        tgt: tgt.into(),
        kind: kind.into(),
        name: name.map(Name::from),
    }
}

/// A tree of nodes `(anchor, value)`, each after the first with its parent and
/// the edge to it.
fn tree(root: &str, rest: &[(u32, E<'_>, Option<&str>)]) -> WInstance {
    let mut nodes = HashMap::from([(0, Node::new(0, root))]);
    let mut arcs = Vec::new();
    for (id, (parent, label, value)) in (1u32..).zip(rest) {
        let mut node = Node::new(id, label.1);
        if let Some(value) = value {
            node = node.with_value(FieldPresence::Present(Value::Str((*value).to_owned())));
        }
        nodes.insert(id, node);
        arcs.push((*parent, id, edge(*label)));
    }
    WInstance::new(nodes, arcs, vec![], 0, root.into())
}

/// The nodes of a view by the path of names to them.
fn shown(view: &WInstance) -> BTreeMap<String, Vec<String>> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut pending = vec![(view.root, String::new())];
    while let Some((id, path)) = pending.pop() {
        let node = &view.nodes[&id];
        out.entry(path.clone())
            .or_default()
            .push(format!("{}={:?}", node.anchor, node.value));
        for (name, value) in &node.extra_fields {
            out.entry(format!("{path}.{name}"))
                .or_default()
                .push(format!("{value:?}"));
        }
        for (parent, child, label) in &view.arcs {
            if *parent == id {
                let name = label.name.as_deref().unwrap_or("_");
                pending.push((*child, format!("{path}.{name}")));
            }
        }
    }
    for values in out.values_mut() {
        values.sort();
    }
    out
}

/// The lenses of `steps`, each at the target schema of the one before.
fn in_sequence(steps: &[ProtolensChain], schema: &Schema) -> Vec<Lens> {
    let protocol = Protocol::default();
    let mut lenses: Vec<Lens> = Vec::new();
    for step in steps {
        let running = lenses.last().map_or(schema, |lens| &lens.tgt_schema);
        let lens = step.instantiate(running, &protocol).expect("a step");
        lenses.push(lens);
    }
    lenses
}

type Shown = Result<BTreeMap<String, Vec<String>>, ()>;

fn sequential_view(lenses: &[Lens], source: &WInstance) -> Shown {
    let mut view = source.clone();
    for lens in lenses {
        view = get(lens, &view).map_err(|_| ())?.0;
    }
    Ok(shown(&view))
}

/// The chain of `steps` shows what its steps show in sequence, or is no one lens.
fn agrees(schema: &Schema, steps: &[ProtolensChain], source: &WInstance) {
    let lenses = in_sequence(steps, schema);
    let sequential = sequential_view(&lenses, source);
    let chain = combinators::pipeline(steps.to_vec());
    let Ok(fused) = chain.instantiate(schema, &Protocol::default()) else {
        return;
    };
    let at_once = get(&fused, source)
        .map(|(view, _)| shown(&view))
        .map_err(|_| ());
    assert_eq!(at_once, sequential);
}

fn one(step: panproto_lens::Protolens) -> ProtolensChain {
    ProtolensChain::new(vec![step])
}

#[test]
fn lifting_a_two_step_chain_along_identity_preserves_get() {
    let protocol = Protocol::default();
    let label = ("r", "x", "prop", Some("x"));
    let s = schema(&[("r", "object"), ("x", "string")], &[label]);
    let source = tree("r", &[(0, label, Some("value"))]);
    let chain = ProtolensChain::new(vec![
        elementary::rename_op("prop", "attr"),
        elementary::rename_op("attr", "next"),
    ]);
    let identity = TheoryMorphism {
        name: "identity".into(),
        domain: "fixture".into(),
        codomain: "fixture".into(),
        sort_map: HashMap::new(),
        op_map: HashMap::new(),
    };

    let expected = chain
        .instantiate_staged(&s, &protocol)
        .unwrap()
        .get(&source)
        .unwrap()
        .0;
    assert_eq!(expected.arcs, [(0, 1, edge(("r", "x", "next", Some("x"))))]);
    assert_eq!(expected.nodes[&1].value, source.nodes[&1].value);

    let lifted = panproto_lens::lift_chain(&chain, &identity);
    let actual = lifted
        .instantiate_staged(&s, &protocol)
        .expect("lifting along identity preserves an applicable chain")
        .get(&source)
        .unwrap()
        .0;
    assert_eq!(actual.arcs, expected.arcs);
    assert_eq!(shown(&actual), shown(&expected));
    assert_eq!(lifted.to_json().unwrap(), chain.to_json().unwrap());
}

#[test]
fn lifting_a_step_along_theory_identity_preserves_get_and_checks() {
    use panproto_gat::{Operation, Sort, Theory};

    let theory = Theory::new(
        "fixture_theory",
        vec![Sort::simple("object"), Sort::simple("string")],
        vec![Operation::new(
            "prop",
            vec![("parent".into(), "object".into())],
            "string",
        )],
        vec![],
    );
    let identity = TheoryMorphism::identity(&theory);
    let protocol = Protocol {
        name: "fixture".to_owned(),
        schema_theory: theory.name.to_string(),
        ..Protocol::default()
    };
    let s = SchemaBuilder::new(&protocol)
        .vertex("r", "object", None)
        .unwrap()
        .vertex("x", "string", None)
        .unwrap()
        .edge("r", "x", "prop", Some("x"))
        .unwrap()
        .build()
        .unwrap();
    let source = tree("r", &[(0, ("r", "x", "prop", Some("x")), Some("value"))]);
    let step = elementary::rename_op("prop", "attr");
    let lifted = panproto_lens::lift_protolens(&step, &identity);
    let lens = lifted.instantiate_checked(&s, &protocol).unwrap();
    assert_eq!(lens.src_schema.protocol, protocol.name);
    assert_eq!(lens.tgt_schema.protocol, protocol.name);
    let (view, complement) = get(&lens, &source).unwrap();
    assert_eq!(view.arcs, [(0, 1, edge(("r", "x", "attr", Some("x"))))]);
    assert_eq!(view.nodes[&1].value, source.nodes[&1].value);
    assert_eq!(put(&lens, &view, &complement).unwrap().arcs, source.arcs);

    let missing = SchemaBuilder::new(&protocol)
        .vertex("r", "object", None)
        .unwrap()
        .build()
        .unwrap();
    assert!(matches!(
        lifted.instantiate_checked(&missing, &protocol),
        Err(panproto_lens::LensError::ProtolensInapplicable { .. }),
    ));

    let cross_theory = TheoryMorphism {
        codomain: "other_theory".into(),
        ..identity
    };
    assert!(matches!(
        panproto_lens::lift_protolens(&step, &cross_theory).source.transform,
        TheoryTransform::Pullback(morphism) if morphism == cross_theory,
    ));
}

// ---------------------------------------------------------------------------
// Scoped steps
// ---------------------------------------------------------------------------

fn scoped_schema() -> Schema {
    schema(
        &[
            ("r", "object"),
            ("r.title", "string"),
            ("r.items", "object"),
            ("r.items.x", "string"),
        ],
        &[
            ("r", "r.title", "prop", Some("title")),
            ("r", "r.items", "prop", Some("items")),
            ("r.items", "r.items.x", "prop", Some("x")),
        ],
    )
}

fn scoped_record() -> WInstance {
    tree(
        "r",
        &[
            (0, ("r", "r.title", "prop", Some("title")), Some("T")),
            (0, ("r", "r.items", "prop", Some("items")), None),
            (2, ("r.items", "r.items.x", "prop", Some("x")), Some("X")),
        ],
    )
}

#[test]
fn a_scoped_rename_leaves_what_is_outside_its_scope() {
    let step = one(elementary::scoped(
        "r.items",
        elementary::rename_op("prop", "attr"),
    ));
    let lens = step
        .instantiate(&scoped_schema(), &Protocol::default())
        .unwrap();
    let view = shown(&get(&lens, &scoped_record()).unwrap().0);
    assert_eq!(
        view.keys().collect::<Vec<_>>(),
        ["", ".items", ".items.x", ".title"]
    );
}

#[test]
fn a_scoped_pullback_leaves_what_is_outside_its_scope() {
    let ops: HashMap<Arc<str>, Arc<str>> = HashMap::from([("prop".into(), "attr".into())]);
    let morphism = TheoryMorphism::new("rename", "a", "b", HashMap::new(), ops);
    let mut inner = elementary::rename_op("prop", "attr");
    inner.target.transform = TheoryTransform::Pullback(morphism);
    let step = one(elementary::scoped("r.items", inner));
    let lens = step
        .instantiate(&scoped_schema(), &Protocol::default())
        .unwrap();
    let view = shown(&get(&lens, &scoped_record()).unwrap().0);
    assert_eq!(
        view.keys().collect::<Vec<_>>(),
        ["", ".items", ".items.x", ".title"]
    );
}

#[test]
fn a_scoped_removal_by_kind_removes_nothing_outside_its_scope() {
    let step = one(elementary::scoped(
        "r.items",
        elementary::remove_sort("string"),
    ));
    let lens = step
        .instantiate(&scoped_schema(), &Protocol::default())
        .unwrap();
    let view = shown(&get(&lens, &scoped_record()).unwrap().0);
    assert_eq!(view.keys().collect::<Vec<_>>(), ["", ".items", ".title"]);
}

#[test]
fn a_scoped_removal_of_a_shared_vertex_leaves_no_dangling_edge() {
    let s = schema(
        &[("r", "object"), ("i", "object"), ("x", "string")],
        &[
            ("r", "x", "prop", Some("x")),
            ("r", "i", "prop", Some("i")),
            ("i", "x", "prop", Some("x")),
        ],
    );
    let step = one(elementary::scoped("i", elementary::remove_sort("x")));
    let lens = step.instantiate(&s, &Protocol::default()).unwrap();
    for edge in lens.tgt_schema.edges.keys() {
        assert!(lens.tgt_schema.vertices.contains_key(&edge.tgt), "{edge:?}");
    }
    let source = tree(
        "r",
        &[
            (0, ("r", "x", "prop", Some("x")), Some("X")),
            (0, ("r", "i", "prop", Some("i")), None),
            (2, ("i", "x", "prop", Some("x")), Some("Y")),
        ],
    );
    let view = shown(&get(&lens, &source).unwrap().0);
    assert_eq!(view.keys().collect::<Vec<_>>(), ["", ".i"]);
}

/// Tags and authors are of one vertex. The chain removes the list by the kind
/// that its first step gives it.
#[test]
fn a_removal_by_kind_reads_the_kind_that_an_earlier_step_gives() {
    let s = schema(
        &[("r", "object"), ("tags", "array"), ("label", "string")],
        &[
            ("r", "tags", "prop", Some("tags")),
            ("tags", "label", "item", None),
            ("r", "label", "prop", Some("author")),
        ],
    );
    let source = tree(
        "r",
        &[
            (0, ("r", "label", "prop", Some("author")), Some("A")),
            (0, ("r", "tags", "prop", Some("tags")), None),
            (2, ("tags", "label", "item", None), Some("T")),
        ],
    );
    let steps = [
        one(elementary::rename_sort("array", "list")),
        combinators::remove_field("list"),
    ];
    agrees(&s, &steps, &source);
    let chain = combinators::pipeline(steps.to_vec());
    if let Ok(lens) = chain.instantiate(&s, &Protocol::default()) {
        let view = shown(&get(&lens, &source).unwrap().0);
        assert_eq!(view.keys().collect::<Vec<_>>(), ["", ".author"]);
    }
}

#[test]
fn a_scoped_chain_is_the_chain_of_its_scoped_steps() {
    let s = schema(
        &[("r", "object"), ("i", "object"), ("b", "string")],
        &[("r", "i", "prop", Some("i")), ("i", "b", "prop", Some("b"))],
    );
    let source = tree(
        "r",
        &[
            (0, ("r", "i", "prop", Some("i")), None),
            (1, ("i", "b", "prop", Some("b")), Some("B")),
        ],
    );
    let nest = combinators::nest_field(
        "i",
        "b",
        "n",
        "object",
        "prop",
        Some(Name::from("b")),
        "n",
        "b",
    );
    let remove = combinators::remove_field("b");
    let inner = combinators::pipeline(vec![nest.clone(), remove.clone()])
        .fuse()
        .unwrap();
    let mapped = one(combinators::map_items("i", inner));
    let steps: Vec<ProtolensChain> = [nest, remove]
        .iter()
        .map(|step| one(combinators::map_items("i", step.fuse().unwrap())))
        .collect();
    let sequential = sequential_view(&in_sequence(&steps, &s), &source);
    if let Ok(lens) = mapped.instantiate(&s, &Protocol::default()) {
        let at_once = get(&lens, &source).map(|(v, _)| shown(&v)).map_err(|_| ());
        assert_eq!(at_once, sequential);
    }
}

// ---------------------------------------------------------------------------
// Parallel edges and nesting
// ---------------------------------------------------------------------------

fn parallel() -> (Schema, WInstance, WInstance) {
    let s = schema(
        &[("r", "object"), ("l", "string")],
        &[
            ("r", "l", "prop", Some("author")),
            ("r", "l", "prop", Some("editor")),
        ],
    );
    let author = tree("r", &[(0, ("r", "l", "prop", Some("author")), Some("A"))]);
    let both = tree(
        "r",
        &[
            (0, ("r", "l", "prop", Some("author")), Some("A")),
            (0, ("r", "l", "prop", Some("editor")), Some("E")),
        ],
    );
    (s, author, both)
}

fn nest(name: &str, through: &str) -> ProtolensChain {
    combinators::nest_field(
        "r",
        "l",
        through,
        "object",
        "prop",
        Some(Name::from(name)),
        through,
        name,
    )
}

#[test]
fn nesting_one_of_two_parallel_edges_after_the_other_is_dropped() {
    let (s, author, both) = parallel();
    let steps = [
        one(elementary::drop_edge("r", "l", Some(Name::from("author")))),
        nest("editor", "x"),
    ];
    agrees(&s, &steps, &author);
    agrees(&s, &steps, &both);
    let lenses = in_sequence(&steps, &s);
    assert_eq!(
        sequential_view(&lenses, &author)
            .unwrap()
            .keys()
            .collect::<Vec<_>>(),
        [""]
    );
    assert_eq!(
        sequential_view(&lenses, &both).unwrap()[".x.editor"],
        ["l=Some(Present(Str(\"E\")))"]
    );
}

/// An expansion is by pair of vertices, so one of two parallel edges cannot be
/// nested: no value shows under the other's name.
#[test]
fn nesting_one_of_two_parallel_edges_shows_no_value_elsewhere() {
    let (s, _, both) = parallel();
    let chain = nest("editor", "x");
    if let Ok(lens) = chain.instantiate(&s, &Protocol::default()) {
        let view = shown(&get(&lens, &both).unwrap().0);
        assert_eq!(view[".author"], ["l=Some(Present(Str(\"A\")))"]);
        assert_eq!(view[".x.editor"], ["l=Some(Present(Str(\"E\")))"]);
    }
    let two = combinators::pipeline(vec![nest("author", "x"), nest("editor", "y")]);
    if let Ok(lens) = two.instantiate(&s, &Protocol::default()) {
        let view = shown(&get(&lens, &both).unwrap().0);
        assert_eq!(view[".x.author"], ["l=Some(Present(Str(\"A\")))"]);
        assert_eq!(view[".y.editor"], ["l=Some(Present(Str(\"E\")))"]);
    }
}

// ---------------------------------------------------------------------------
// Contraction in the schema of its step
// ---------------------------------------------------------------------------

fn contracting(direct: bool) -> (Schema, WInstance) {
    let mut edges = vec![("r", "d", "prop", Some("d")), ("d", "x", "prop", Some("x"))];
    if direct {
        edges.push(("r", "x", "prop", Some("y")));
    }
    let s = schema(&[("r", "object"), ("d", "object"), ("x", "string")], &edges);
    let source = tree(
        "r",
        &[
            (0, ("r", "d", "prop", Some("d")), None),
            (1, ("d", "x", "prop", Some("x")), Some("X")),
        ],
    );
    (s, source)
}

#[test]
fn a_contraction_resolves_in_the_schema_of_its_step() {
    let (s, source) = contracting(true);
    agrees(
        &s,
        &[
            one(elementary::drop_sort("d")),
            one(elementary::drop_edge("r", "x", Some(Name::from("y")))),
            one(elementary::add_edge("r", "x", "z", "prop")),
        ],
        &source,
    );
}

#[test]
fn a_refused_contraction_is_not_resolved_by_a_later_edge() {
    let (s, source) = contracting(false);
    agrees(
        &s,
        &[
            one(elementary::drop_sort("d")),
            one(elementary::add_edge("r", "x", "z", "prop")),
        ],
        &source,
    );
}

#[test]
fn a_hoisted_field_that_a_later_step_drops_does_not_appear_in_an_added_edge() {
    let (s, source) = contracting(false);
    agrees(
        &s,
        &[
            combinators::hoist_field("r", "d", "x"),
            one(elementary::drop_edge("r", "x", Some(Name::from("x")))),
            one(elementary::add_edge("r", "x", "z", "prop")),
        ],
        &source,
    );
}

#[test]
fn a_refused_contraction_is_not_passed_over_by_a_later_removal() {
    let (s, source) = contracting(false);
    agrees(
        &s,
        &[
            one(elementary::drop_sort("d")),
            combinators::remove_field("x"),
        ],
        &source,
    );
}

#[test]
fn an_edge_added_beside_a_contraction_does_not_unsettle_it() {
    let (s, source) = contracting(true);
    agrees(
        &s,
        &[
            one(elementary::drop_sort("d")),
            one(elementary::add_edge("r", "x", "z", "prop")),
        ],
        &source,
    );
}

// ---------------------------------------------------------------------------
// Default fields and reads across stages
// ---------------------------------------------------------------------------

#[test]
fn a_step_on_a_field_that_an_earlier_step_added() {
    let s = schema(
        &[("r", "object"), ("a", "string"), ("b", "string")],
        &[("r", "a", "prop", Some("a")), ("r", "b", "prop", Some("b"))],
    );
    let source = tree(
        "r",
        &[
            (0, ("r", "a", "prop", Some("a")), Some("A")),
            (0, ("r", "b", "prop", Some("b")), Some("B")),
        ],
    );
    let add =
        || combinators::add_field_with_label("r", "n", "n", "string", Value::Str("NEW".to_owned()));
    let later: Vec<ProtolensChain> = vec![
        combinators::remove_field("n"),
        combinators::rename_field("r", "n", "n", "z"),
        one(elementary::drop_edge("r", "n", Some(Name::from("n")))),
        one(elementary::add_edge("r", "n", "m", "prop")),
        one(elementary::drop_sort("n")),
    ];
    for step in later {
        agrees(&s, &[add(), step], &source);
    }
    // The vertex alone has no place for its default; a later edge gives none.
    agrees(
        &s,
        &[
            one(elementary::add_sort(
                "n",
                "string",
                Value::Str("NEW".to_owned()),
            )),
            one(elementary::add_edge("r", "n", "n", "prop")),
        ],
        &source,
    );
}

#[test]
fn a_coercion_reads_the_edge_kind_given_by_an_earlier_step() {
    use panproto_expr::{BuiltinOp, Expr, Literal};
    use panproto_gat::{CoercionClass, TheoryConstraint, TheoryEndofunctor};
    use panproto_lens::{ComplementConstructor, Composition, Protolens, StagedLens};
    use panproto_schema::CoercionSpec;

    let label = ("r", "x", "prop", Some("x"));
    let mut s = schema(&[("r", "object"), ("x", "string")], &[label]);
    s.coercions.insert(
        ("string".into(), "boolean".into()),
        CoercionSpec {
            forward: Expr::Builtin(
                BuiltinOp::HasEdge,
                vec![
                    Expr::Lit(Literal::Int(0)),
                    Expr::Lit(Literal::Str("renamed".into())),
                ],
            ),
            inverse: None,
            class: CoercionClass::Opaque,
        },
    );

    let rename = elementary::rename_op("prop", "renamed");
    let read_edge = Protolens {
        name: "read_edge".into(),
        source: TheoryEndofunctor {
            name: "id".into(),
            precondition: TheoryConstraint::Unconstrained,
            transform: TheoryTransform::Identity,
        },
        target: TheoryEndofunctor {
            name: "boolean".into(),
            precondition: TheoryConstraint::Unconstrained,
            transform: TheoryTransform::ChangeSchemaVertexKind {
                vertex_id: "x".into(),
                old_kind: "string".into(),
                new_kind: "boolean".into(),
            },
        },
        complement_constructor: ComplementConstructor::Empty,
        composition: Composition::Step,
    };
    let source = tree("r", &[(0, label, Some("before"))]);
    let protocol = Protocol::default();
    let first = rename.instantiate(&s, &protocol).unwrap();
    let second = read_edge.instantiate(&first.tgt_schema, &protocol).unwrap();
    let sequential = StagedLens::new(first, vec![second])
        .unwrap()
        .get(&source)
        .unwrap()
        .0;
    assert_eq!(
        sequential.nodes[&1].value,
        Some(FieldPresence::Present(Value::Bool(true)))
    );

    let chain = ProtolensChain::new(vec![rename, read_edge]);
    let candidate = chain.instantiate_staged(&s, &protocol).unwrap();
    let actual = candidate.get(&source).unwrap().0;
    assert_eq!(
        actual.nodes[&1].value,
        sequential.nodes[&1].value,
        "chain ran as {} stage(s)",
        candidate.stage_count(),
    );
}

// ---------------------------------------------------------------------------
// Drivers, edit lenses, declarations
// ---------------------------------------------------------------------------

struct Counting(AtomicUsize);

impl panproto_lens::enrichment_registry::LayoutEnricher for Counting {
    fn enrich(
        &self,
        schema: &Schema,
        _: &LayoutPolicySpec,
    ) -> Result<Schema, panproto_lens::LensError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(schema.clone())
    }
}

#[test]
fn a_chain_evaluates_each_transform_once() {
    let driver = Arc::new(Counting(AtomicUsize::new(0)));
    panproto_lens::enrichment_registry::register_enricher(
        EnrichmentKind::Layout,
        "counting",
        driver.clone(),
    );
    let mut enrich = elementary::rename_sort("absent", "absent2");
    enrich.source.precondition = panproto_gat::TheoryConstraint::Unconstrained;
    enrich.target.precondition = panproto_gat::TheoryConstraint::Unconstrained;
    enrich.target.transform = TheoryTransform::AddEnrichment {
        kind: EnrichmentKind::Layout,
        enricher: "counting".into(),
        policy: LayoutPolicySpec::default(),
    };
    enrich.complement_constructor = panproto_lens::ComplementConstructor::Empty;
    let chain = combinators::pipeline(vec![one(enrich), combinators::remove_field("r.title")]);
    let _ = chain.instantiate(&scoped_schema(), &Protocol::default());
    assert_eq!(driver.0.load(Ordering::SeqCst), 1);
    driver.0.store(0, Ordering::SeqCst);
    let _ = chain.instantiate_staged(&scoped_schema(), &Protocol::default());
    assert_eq!(driver.0.load(Ordering::SeqCst), 1);
}

#[test]
fn an_edit_lens_that_severs_an_edge_is_no_isomorphism() {
    let (s, _, _) = parallel();
    let mut compiled = panproto_inst::CompiledMigration {
        surviving_verts: s.vertices.keys().cloned().collect(),
        surviving_edges: s.edges.keys().cloned().collect(),
        ..Default::default()
    };
    let cut = edge(("r", "l", "prop", Some("author")));
    compiled.severed.insert(cut);
    let lens = Lens {
        compiled,
        src_schema: s.clone(),
        tgt_schema: s,
    };
    let edit = EditLens::from_lens(lens, Protocol::default());
    assert_ne!(edit.optic_kind(), panproto_lens::OpticKind::Iso);
}

#[test]
fn removing_the_field_of_a_key_leaves_a_schema_whose_lens_runs() {
    use panproto_schema::{Key, KeyPart, KeyRole, KeyScope};
    let mut s = schema(
        &[("t", "object"), ("t.id", "string"), ("t.x", "string")],
        &[
            ("t", "t.id", "prop", Some("id")),
            ("t", "t.x", "prop", Some("x")),
        ],
    );
    s.declarations.keys.insert(
        "t".into(),
        vec![Key {
            id: "by-id".into(),
            parts: vec![KeyPart::Path(vec![edge(("t", "t.id", "prop", Some("id")))])],
            role: KeyRole::Primary,
            scope: KeyScope::Global,
            equality: Vec::new(),
        }],
    );
    let source = tree(
        "t",
        &[
            (0, ("t", "t.id", "prop", Some("id")), Some("1")),
            (0, ("t", "t.x", "prop", Some("x")), Some("X")),
        ],
    );
    for chain in [
        combinators::remove_field("t.id"),
        one(elementary::drop_sort("t.id")),
    ] {
        let lens = chain.instantiate(&s, &Protocol::default()).unwrap();
        let (view, complement) = get(&lens, &source).unwrap();
        assert_eq!(shown(&view).keys().collect::<Vec<_>>(), ["", ".x"]);
        assert_eq!(
            shown(&put(&lens, &view, &complement).unwrap()),
            shown(&source)
        );
    }
}

fn parent_held_default_fixture() -> (Schema, ProtolensChain, ProtolensChain) {
    let s = schema(
        &[
            ("r", "object"),
            ("p", "object"),
            ("q", "object"),
            ("q.n", "string"),
        ],
        &[
            ("r", "p", "prop", Some("p")),
            ("r", "q", "prop", Some("q")),
            ("q", "q.n", "prop", Some("n")),
        ],
    );
    let add = combinators::add_field_with_label(
        "p",
        "p.n",
        "n",
        "string",
        Value::Str("default".to_owned()),
    );
    let rename_other = combinators::rename_field("q", "q.n", "n", "other");
    (s, add, rename_other)
}

#[test]
fn a_chain_refuses_changes_to_the_edge_of_a_parent_held_default() {
    use panproto_gat::{TheoryConstraint, TheoryEndofunctor};
    use panproto_lens::{ComplementConstructor, Composition, LensError, Protolens};

    let protocol = Protocol::default();
    let (s, add, rename_other) = parent_held_default_fixture();
    let retype = one(Protolens {
        name: "retype_default".into(),
        source: TheoryEndofunctor {
            name: "id".into(),
            precondition: TheoryConstraint::Unconstrained,
            transform: TheoryTransform::Identity,
        },
        target: TheoryEndofunctor {
            name: "retype_default".into(),
            precondition: TheoryConstraint::Unconstrained,
            transform: TheoryTransform::ChangeSchemaVertexKind {
                vertex_id: "p.n".into(),
                old_kind: "string".into(),
                new_kind: "boolean".into(),
            },
        },
        complement_constructor: ComplementConstructor::Empty,
        composition: Composition::Step,
    });
    let mutations = [
        combinators::rename_field("p", "p.n", "n", "z"),
        combinators::remove_field("p.n"),
        one(elementary::drop_edge("p", "p.n", Some(Name::from("n")))),
        combinators::nest_field(
            "p",
            "p.n",
            "p.inner",
            "object",
            "prop",
            Some(Name::from("n")),
            "inner",
            "n",
        ),
        combinators::hoist_field("r", "p", "p.n"),
        retype,
        one(elementary::add_edge("p.n", "q.n", "child", "prop")),
        one(elementary::add_edge("p", "q.n", "n", "prop")),
    ];
    let stage_name = |chain: &ProtolensChain| {
        chain
            .steps
            .iter()
            .map(|step| step.name.as_str())
            .collect::<Vec<_>>()
            .join(".")
    };
    let added_name = stage_name(&add);

    for mutation in mutations {
        let changed_name = stage_name(&mutation);
        let chain = combinators::pipeline(vec![add.clone(), rename_other.clone(), mutation]);
        let fused = chain.fuse().unwrap();
        let expect_refusal = |error: LensError| {
            assert!(
                matches!(
                    &error,
                    LensError::DefaultFieldChanged { added_by, changed_by, edge }
                        if added_by.as_str() == added_name
                            && changed_by.as_str() == changed_name
                            && **edge == crate::edge(("p", "p.n", "prop", Some("n")))
                ),
                "{added_name} followed by {changed_name} gave {error:?}",
            );
        };
        expect_refusal(chain.instantiate(&s, &protocol).unwrap_err());
        expect_refusal(chain.instantiate_staged(&s, &protocol).unwrap_err());
        expect_refusal(fused.instantiate(&s, &protocol).unwrap_err());
        let sequential = chain.instantiate_sequential(&s, &protocol);
        assert!(
            sequential.is_err(),
            "{changed_name} was accepted sequentially"
        );
        if let Err(error) = sequential {
            expect_refusal(error);
        }
    }
}

#[test]
fn a_same_named_field_on_another_parent_can_be_renamed() {
    let protocol = Protocol::default();
    let (s, add, rename_other) = parent_held_default_fixture();
    let unrelated = combinators::pipeline(vec![add, rename_other]);
    let source = tree(
        "r",
        &[
            (0, ("r", "p", "prop", Some("p")), None),
            (0, ("r", "q", "prop", Some("q")), None),
            (2, ("q", "q.n", "prop", Some("n")), Some("unrelated")),
        ],
    );
    let expected = unrelated.instantiate_staged(&s, &protocol).unwrap();
    let (view, _) = expected.get(&source).unwrap();
    assert_eq!(
        view.nodes[&1].extra_fields.get("n"),
        Some(&Value::Str("default".into()))
    );
    assert_eq!(view.arcs[2].2.name.as_deref(), Some("other"));
    let fused = unrelated.instantiate(&s, &protocol).unwrap();
    assert_eq!(shown(&get(&fused, &source).unwrap().0), shown(&view));
}
