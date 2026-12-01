#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
//! Lenses that rewrite a field held by a child of its record's node.
//!
//! The cases are in `tests/fixtures/child_rewrites/cases.json`, shared with
//! the Python suite. Each has a source record, the view `get` shows of it,
//! and for each edited view the source `put` gives, or that it refuses. The
//! views are put both through JSON (parsed, aligned and folded) and, where
//! the edit changes values the view holds on children, in memory.

use std::collections::HashSet;

use panproto_core::expr::Expr;
use panproto_core::gat::{CoercionClass, Name};
use panproto_core::inst::value::FieldPresence;
use panproto_core::inst::{
    CaseBranch, CompiledMigration, FieldTransform, PutDomainError, Value, WInstance, parse_json,
    to_json,
};
use panproto_core::lens::{
    self, Complement, Lens, LensShape, TreeShape, check_get_put, check_put_get, get, put,
};
use panproto_core::schema::{Protocol, Schema};
use serde_json::Value as Json;

const ROOT: &str = "com.example.note:body";

fn cases() -> Vec<Json> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/child_rewrites/cases.json"
    );
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// An expression written as source text, or as the expression itself.
fn expr(source: &Json) -> Expr {
    let Some(text) = source.as_str() else {
        return serde_json::from_value(source.clone()).unwrap();
    };
    let tokens = panproto_expr_parser::tokenize(text).unwrap();
    panproto_expr_parser::parse(&tokens).unwrap()
}

fn text(json: &Json) -> String {
    json.as_str().unwrap().to_owned()
}

fn transform(json: &Json) -> FieldTransform {
    let inverse = json.get("from").map(expr);
    let coercion_class = if inverse.is_some() {
        CoercionClass::Iso
    } else {
        CoercionClass::Projection
    };
    if let Some(key) = json.get("rewrite") {
        FieldTransform::ApplyExpr {
            key: text(key),
            expr: expr(&json["to"]),
            inverse,
            coercion_class,
        }
    } else if let Some(key) = json.get("compute") {
        FieldTransform::ComputeField {
            target_key: text(key),
            expr: expr(&json["to"]),
            inverse,
            coercion_class,
        }
    } else if let Some(old) = json.get("rename") {
        FieldTransform::RenameField {
            old_key: text(old),
            new_key: text(&json["as"]),
        }
    } else if let Some(key) = json.get("drop") {
        FieldTransform::DropField { key: text(key) }
    } else if let Some(key) = json.get("add") {
        FieldTransform::AddField {
            key: text(key),
            value: json["value"]
                .as_i64()
                .map_or_else(|| Value::Str(text(&json["value"])), Value::Int),
        }
    } else if let Some(keys) = json.get("keep") {
        FieldTransform::KeepFields {
            keys: keys.as_array().unwrap().iter().map(text).collect(),
        }
    } else {
        FieldTransform::Case {
            branches: json["case"]
                .as_array()
                .unwrap()
                .iter()
                .map(|branch| CaseBranch {
                    predicate: expr(&branch[0]),
                    transforms: branch[1]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(transform)
                        .collect(),
                })
                .collect(),
        }
    }
}

struct Case {
    json: Json,
    protocol: Protocol,
    lens: Lens,
}

impl Case {
    fn all() -> Vec<Self> {
        cases().into_iter().map(Self::new).collect()
    }

    fn new(json: Json) -> Self {
        let mut defs = serde_json::json!({"main": {"type": "record", "key": "any", "record": {
            "type": "object", "properties": json["properties"],
        }}});
        if let Some(more) = json.get("defs").and_then(Json::as_object) {
            for (name, def) in more {
                defs[name] = def.clone();
            }
        }
        let lexicon = serde_json::json!({"lexicon": 1, "id": "com.example.note", "defs": defs});
        let schema: Schema =
            panproto_protocols::parse_schema_bundle("atproto", &[lexicon]).unwrap();
        let program = |transforms: &Json| -> Vec<FieldTransform> {
            transforms
                .as_array()
                .unwrap()
                .iter()
                .map(transform)
                .collect()
        };
        let programs: Vec<(Name, Vec<FieldTransform>)> = json.get("programs").map_or_else(
            || vec![(text(&json["at"]).into(), program(&json["transforms"]))],
            |programs| {
                programs
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(anchor, transforms)| (anchor.as_str().into(), program(transforms)))
                    .collect()
            },
        );
        let lens = Lens {
            compiled: CompiledMigration {
                surviving_verts: schema.vertices.keys().cloned().collect::<HashSet<_>>(),
                surviving_edges: schema.edges.keys().cloned().collect(),
                field_transforms: programs.into_iter().collect(),
                ..CompiledMigration::default()
            },
            src_schema: schema.clone(),
            tgt_schema: schema,
        };
        Self {
            json,
            protocol: panproto_protocols::atproto::protocol(),
            lens,
        }
    }

    fn name(&self) -> &str {
        self.json["name"].as_str().unwrap()
    }

    fn read(&self, json: &Json) -> WInstance {
        parse_json(&self.lens.src_schema, &self.protocol, ROOT, json).unwrap()
    }

    fn write(&self, tree: &WInstance) -> Json {
        to_json(&self.lens.src_schema, tree).unwrap()
    }

    fn source(&self) -> WInstance {
        self.read(&self.json["source"])
    }

    /// Put a JSON view, as every serialized entry point does: through
    /// [`lens::gate::put_serialized`], which each of them calls.
    fn put_json(&self, view: &Json, complement: &Complement) -> Result<Json, lens::LensError> {
        lens::gate::put_serialized(&self.lens, &self.protocol, &self.protocol, view, complement)
            .map_err(|error| match error {
                lens::gate::SerializedPutError::Lens(error) => error,
                other => lens::LensError::ComplementMismatch {
                    detail: other.to_string(),
                },
            })
    }

    /// A case of a fixture whose programs are the operations themselves,
    /// as `serde` writes them.
    fn raw(json: Json) -> Self {
        let mut case = Self::new(serde_json::json!({
            "name": json["name"], "properties": json["properties"], "defs": json["defs"],
            "programs": {}, "source": json["source"], "view": json["view"],
        }));
        case.lens.compiled.field_transforms = json["programs"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(anchor, transforms)| {
                (
                    Name::from(anchor.as_str()),
                    serde_json::from_value::<Vec<FieldTransform>>(transforms.clone()).unwrap(),
                )
            })
            .collect();
        case.json = json;
        case
    }
}

/// `found` against the expected source, which is the string `refused` where
/// put refuses.
fn check(failures: &mut Vec<String>, what: &str, expected: &Json, found: &Result<Json, String>) {
    let agrees = found
        .as_ref()
        .map_or_else(|_| expected == "refused", |found| found == expected);
    if !agrees {
        failures.push(format!("{what}: expected {expected}, found {found:?}"));
    }
}

fn report(failures: &[String]) {
    assert!(
        failures.is_empty(),
        "{} cases fail:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn get_shows_the_recorded_view() {
    let mut failures = Vec::new();
    for case in Case::all() {
        let (view, _) = get(&case.lens, &case.source()).unwrap();
        let found = case.write(&view);
        check(&mut failures, case.name(), &case.json["view"], &Ok(found));
    }
    report(&failures);
}

#[test]
fn an_unedited_view_puts_back_the_source() {
    let mut failures = Vec::new();
    for case in Case::all() {
        let source = case.source();
        let (view, complement) = get(&case.lens, &source).unwrap();
        match put(&case.lens, &view, &complement) {
            Ok(restored) if lens::instances_equivalent(&restored, &source) => {}
            Ok(restored) => failures.push(format!(
                "{}: {} for {}",
                case.name(),
                case.write(&restored),
                case.json["source"]
            )),
            Err(error) => failures.push(format!("{}: {error}", case.name())),
        }
    }
    report(&failures);
}

#[test]
fn the_strict_law_checks_hold() {
    let mut failures = Vec::new();
    for case in Case::all() {
        let source = case.source();
        if let Err(error) = check_get_put(&case.lens, &source) {
            failures.push(format!("{}: {error}", case.name()));
        }
        if let Err(error) = check_put_get(&case.lens, &source) {
            failures.push(format!("{}: {error}", case.name()));
        }
    }
    report(&failures);
}

#[test]
fn a_view_through_json_puts_back_the_expected_source() {
    let mut failures = Vec::new();
    let mut puts = 0;
    for case in Case::all() {
        let (_, complement) = get(&case.lens, &case.source()).unwrap();
        for expected in case.json["puts"].as_array().unwrap() {
            let what = format!("{} at {}", case.name(), expected["view"]);
            let found = case.put_json(&expected["view"], &complement);
            let found = found.map_err(|error| error.to_string());
            if let Ok(found) = &found {
                let (again, _) = get(&case.lens, &case.read(found)).unwrap();
                let shown = case.write(&again);
                if shown != expected["view"] {
                    failures.push(format!("{what}: put {found}, which shows {shown}"));
                }
            }
            check(&mut failures, &what, &expected["source"], &found);
            puts += 1;
        }
    }
    assert_eq!(puts, 261);
    report(&failures);
}

/// The edits of a view that change only values its root's children hold,
/// put as edits of those nodes.
#[test]
fn a_view_edited_in_memory_puts_back_the_expected_source() {
    let mut failures = Vec::new();
    let (mut edited_in_memory, mut other, mut held_otherwise) = (0, 0, 0);
    for case in Case::all() {
        let (view, complement) = get(&case.lens, &case.source()).unwrap();
        for expected in case.json["puts"].as_array().unwrap() {
            let Some(edited) = edited_in_place(&case, &view, &expected["view"]) else {
                other += 1;
                continue;
            };
            edited_in_memory += 1;
            let found = put(&case.lens, &edited, &complement);
            // In memory, a view that holds on a child a field get holds on the
            // record is one no source's get shows: put refuses it, and the
            // serialized put, which the other tests check, reads it.
            if found.is_err() && expected["source"] != "refused" {
                let source = expected
                    .get("memory")
                    .unwrap_or_else(|| &expected["source"]);
                let (again, taken) = get(&case.lens, &case.read(source)).unwrap();
                let again =
                    lens::align_view_to_complement(&case.lens, &again, &complement).unwrap();
                if TreeShape::equivalent(
                    &edited,
                    &TreeShape::synth_index(&edited, &complement),
                    &again,
                    &TreeShape::synth_index(&again, &taken),
                ) {
                    failures.push(format!(
                        "{} at {}: refused in memory, though get of {source} shows it",
                        case.name(),
                        expected["view"]
                    ));
                }
                held_otherwise += 1;
                continue;
            }
            if let Ok(found) = &found {
                let (again, _) = get(&case.lens, found).unwrap();
                if case.write(&again) != expected["view"] {
                    failures.push(format!(
                        "{} at {}: shows {}",
                        case.name(),
                        expected["view"],
                        case.write(&again)
                    ));
                }
            }
            // The view get returned puts back the source, whatever a view
            // read from its serialization does.
            // A view that holds a field on the record keeps the child that
            // field shadows as it is, which a serialization of it cannot.
            let source = if expected["view"] == case.json["view"] {
                &case.json["source"]
            } else {
                expected
                    .get("memory")
                    .unwrap_or_else(|| &expected["source"])
            };
            check(
                &mut failures,
                &format!("{} at {}", case.name(), expected["view"]),
                source,
                &found
                    .map(|found| case.write(&found))
                    .map_err(|error| error.to_string()),
            );
        }
    }
    assert_eq!((edited_in_memory, other, held_otherwise), (198, 63, 4));
    report(&failures);
}

/// `view` with each scalar member of `shown` that its root shows otherwise
/// set on the child that holds it; nothing when a member is added, removed,
/// structured or shown by a field of the root.
fn edited_in_place(case: &Case, view: &WInstance, shown: &Json) -> Option<WInstance> {
    let before = case.write(view);
    let (before, shown) = (before.as_object()?, shown.as_object()?);
    if !before.keys().eq(shown.keys()) {
        return None;
    }
    let mut edited = view.clone();
    for (key, value) in shown {
        if &before[key] == value {
            continue;
        }
        if view.nodes[&view.root].extra_fields.contains_key(key) {
            return None;
        }
        let presence = match value {
            Json::Null => FieldPresence::Null,
            Json::Bool(b) => FieldPresence::Present(Value::Bool(*b)),
            Json::Number(n) => FieldPresence::Present(
                n.as_i64()
                    .map_or_else(|| Value::Float(n.as_f64().unwrap()), Value::Int),
            ),
            Json::String(s) => FieldPresence::Present(Value::Str(s.clone())),
            Json::Array(_) | Json::Object(_) => return None,
        };
        let (_, child, _) = view
            .arcs
            .iter()
            .find(|(parent, _, edge)| *parent == view.root && edge.name.as_deref() == Some(key))?;
        edited.nodes.get_mut(child).unwrap().value = Some(presence);
    }
    Some(edited)
}

/// Editing a view away and back restores the source.
#[test]
fn an_edit_undone_restores_the_source() {
    let mut failures = Vec::new();
    let mut undone = 0;
    for case in Case::all() {
        if case.json["undo"] != true {
            continue;
        }
        let (_, complement) = get(&case.lens, &case.source()).unwrap();
        for away in case.json["puts"].as_array().unwrap() {
            if away["source"] == "refused" || away["view"]["t"] != case.json["view"]["t"] {
                continue;
            }
            let Ok(there) = case.put_json(&away["view"], &complement) else {
                failures.push(format!("{} at {}", case.name(), away["view"]));
                continue;
            };
            let (_, complement) = get(&case.lens, &case.read(&there)).unwrap();
            let back = case.put_json(&case.json["view"], &complement);
            check(
                &mut failures,
                &format!("{} away to {}", case.name(), away["view"]),
                &case.json["source"],
                &back.map_err(|error| error.to_string()),
            );
            undone += 1;
        }
    }
    assert!(undone > 0);
    report(&failures);
}

/// An edit of a field a default supplies, which a rewrite then changes, is
/// refused as an edit of a derived field: no source value of the field is
/// what the view shows.
#[test]
fn an_edit_of_a_rewritten_default_is_refused_as_derived() {
    let case = Case::new(serde_json::json!({
        "name": "default then rewrite",
        "at": ROOT,
        "properties": {"n": {"type": "string"}, "k": {"type": "string"}},
        "transforms": [
            {"add": "k", "value": "d"},
            {"rewrite": "k", "to": "k ++ \"!\"", "from": "replace k \"!\" \"\""},
        ],
        "source": {"n": "a"},
    }));
    let (view, complement) = get(&case.lens, &case.source()).unwrap();
    assert_eq!(case.write(&view), serde_json::json!({"k": "d!", "n": "a"}));
    for edited in [
        serde_json::json!({"k": "e!", "n": "a"}),
        serde_json::json!({"n": "a"}),
    ] {
        match case.put_json(&edited, &complement) {
            Err(lens::LensError::PutDomain(violation)) => assert!(
                matches!(
                    &*violation,
                    PutDomainError::DerivedCellEdited { field, .. } if field == "k"
                ),
                "{edited}: {violation}"
            ),
            found => panic!("{edited}: {found:?}"),
        }
    }
}

/// The put of each edited view of `case` through `put_json`, against the
/// sources given, `"refused"` where put refuses.
fn check_puts(case: &Case, puts: &[(Json, Json)]) {
    let (view, complement) = get(&case.lens, &case.source()).unwrap();
    let mut failures = Vec::new();
    let unedited = case.write(&view);
    let found = case
        .put_json(&unedited, &complement)
        .map_err(|error| error.to_string());
    check(
        &mut failures,
        &format!("{} unedited", case.name()),
        &case.json["source"],
        &found,
    );
    for (edited, expected) in puts {
        let found = case
            .put_json(edited, &complement)
            .map_err(|error| error.to_string());
        if let Ok(found) = &found {
            let (again, _) = get(&case.lens, &case.read(found)).unwrap();
            if case.write(&again) != *edited {
                failures.push(format!(
                    "{} at {edited}: put {found}, which shows {}",
                    case.name(),
                    case.write(&again)
                ));
            }
        }
        check(
            &mut failures,
            &format!("{} at {edited}", case.name()),
            expected,
            &found,
        );
    }
    report(&failures);
}

/// A guard of the record's program reads a field of a nested record, which
/// that record's own program rewrites: the two fields are read together.
#[test]
fn a_guard_on_a_field_of_a_nested_record_is_searched_with_that_field() {
    let case = Case::new(serde_json::json!({
        "name": "guard through a nested record",
        "properties": {
            "a": {"type": "string"},
            "r": {"type": "object", "properties": {"b": {"type": "string"}}},
        },
        "programs": {
            ROOT: [{"case": [["r.b == \"XY\"", [
                {"rewrite": "a", "to": "concat a \"!\"", "from": "replace a \"!\" \"\""},
            ]]]}],
            "com.example.note:body.r": [{"rewrite": "b", "to": "lower b", "from": "upper b"}],
        },
        "source": {"a": "A", "r": {"b": "XY"}},
    }));
    let (view, _) = get(&case.lens, &case.source()).unwrap();
    assert_eq!(
        case.write(&view),
        serde_json::json!({"a": "A!", "r": {"b": "xy"}})
    );
    check_puts(
        &case,
        &[
            (
                serde_json::json!({"a": "B", "r": {"b": "cd"}}),
                serde_json::json!({"a": "B", "r": {"b": "CD"}}),
            ),
            (
                serde_json::json!({"a": "A!", "r": {"b": "cd"}}),
                serde_json::json!({"a": "A!", "r": {"b": "CD"}}),
            ),
            (
                serde_json::json!({"a": "B!", "r": {"b": "xy"}}),
                serde_json::json!({"a": "B", "r": {"b": "XY"}}),
            ),
        ],
    );
}

/// A guard reading a field by its qualified name `attrs.b` reads `b`.
#[test]
fn a_guard_on_a_qualified_name_is_searched_with_the_field_it_names() {
    let case = Case::new(serde_json::json!({
        "name": "guard through a qualified name",
        "at": ROOT,
        "properties": {"a": {"type": "string"}, "b": {"type": "string"}},
        "transforms": [
            {"rewrite": "b", "to": "lower b", "from": "upper b"},
            {"case": [[
                {"Builtin": ["Eq", [{"Var": "attrs.b"}, {"Lit": {"Str": "xy"}}]]},
                [{"rewrite": "a", "to": "concat a \"!\"", "from": "replace a \"!\" \"\""}],
            ]]},
        ],
        "source": {"a": "A", "b": "XY"},
    }));
    let (view, _) = get(&case.lens, &case.source()).unwrap();
    assert_eq!(case.write(&view), serde_json::json!({"a": "A!", "b": "xy"}));
    check_puts(
        &case,
        &[
            (
                serde_json::json!({"a": "B", "b": "cd"}),
                serde_json::json!({"a": "B", "b": "CD"}),
            ),
            (
                serde_json::json!({"a": "A!", "b": "cd"}),
                serde_json::json!({"a": "A!", "b": "CD"}),
            ),
            (
                serde_json::json!({"a": "B!", "b": "xy"}),
                serde_json::json!({"a": "B", "b": "XY"}),
            ),
        ],
    );
}

/// Two computations of a field from its own value, each with an inverse,
/// are carried back one after the other: a serialized view, whose child
/// holds the result, puts back the source, and edits put back through both.
#[test]
fn a_field_computed_twice_from_itself_reads_back_from_its_serialization() {
    let twice = serde_json::json!([
        {"compute": "d", "to": "d + 1", "from": "d - 1"},
        {"compute": "d", "to": "d + 1", "from": "d - 1"},
    ]);
    let case = Case::new(serde_json::json!({
        "name": "computed twice",
        "at": ROOT,
        "properties": {"d": {"type": "integer"}},
        "transforms": twice,
        "source": {"d": 5},
    }));
    let (view, _) = get(&case.lens, &case.source()).unwrap();
    assert_eq!(case.write(&view), serde_json::json!({"d": 7}));
    check_puts(
        &case,
        &[(serde_json::json!({"d": 9}), serde_json::json!({"d": 7}))],
    );
    let beside = Case::new(serde_json::json!({
        "name": "computed twice beside another field",
        "at": ROOT,
        "properties": {"d": {"type": "integer"}, "e": {"type": "integer"}},
        "transforms": twice,
        "source": {"d": 5, "e": 1},
    }));
    check_puts(
        &beside,
        &[
            (
                serde_json::json!({"d": 7, "e": 4}),
                serde_json::json!({"d": 5, "e": 4}),
            ),
            (
                serde_json::json!({"d": 9, "e": 1}),
                serde_json::json!({"d": 7, "e": 1}),
            ),
        ],
    );
}

/// A rewrite of an item that names the root by its id, through a graph
/// builtin, reads the whole tree: put of the unedited view gives the source
/// back, and an edit of another field of an item is put back.
#[test]
fn a_rewrite_reading_another_element_by_id_is_put_back_on_the_whole_tree() {
    let item = "com.example.note#it";
    for program in [
        serde_json::json!([{"rewrite": "a", "to": "if edge_count(0) > 0 then a else a * 0"}]),
        serde_json::json!([{"case": [["edge_count(0) == 0", [{"rewrite": "a", "to": "a * 0"}]]]}]),
    ] {
        let case = Case::new(serde_json::json!({
            "name": "a rewrite reading the root by its id",
            "properties": {
                "t": {"type": "integer"},
                "items": {"type": "array", "items": {"type": "ref", "ref": "#it"}},
            },
            "defs": {"it": {"type": "object", "properties": {
                "a": {"type": "integer"}, "b": {"type": "integer"},
            }}},
            "programs": {item: program},
            "source": {"t": 1, "items": [{"a": 1, "b": 2}, {"a": 3, "b": 4}]},
        }));
        let (view, complement) = get(&case.lens, &case.source()).unwrap();
        let restored = put(&case.lens, &view, &complement).map(|source| case.write(&source));
        assert_eq!(
            restored.map_err(|error| error.to_string()),
            Ok(case.json["source"].clone())
        );
        check_puts(
            &case,
            &[(
                serde_json::json!({"t": 1, "items": [{"a": 1, "b": 2}, {"a": 3, "b": 9}]}),
                serde_json::json!({"t": 1, "items": [{"a": 1, "b": 2}, {"a": 3, "b": 9}]}),
            )],
        );
    }
}

/// Computations of a field from itself under guards on the source: each
/// guard is decided on the source value, as get decides it.
#[test]
fn computations_of_a_field_under_guards_are_carried_back_on_the_source() {
    let three = serde_json::json!({
        "a": {"type": "integer"}, "b": {"type": "integer"}, "c": {"type": "integer"},
    });
    let guarded = |name: &str, transforms: Json| {
        Case::new(serde_json::json!({
            "name": name,
            "at": ROOT,
            "properties": three,
            "transforms": transforms,
            "source": {"a": 1, "b": 2, "c": 3},
        }))
    };
    let doubled_if_big = serde_json::json!({"case": [["a > 3", [
        {"compute": "a", "to": "a * 2", "from": "a / 2"},
    ]]]});
    let next_if_b_big = serde_json::json!({"case": [["b > 3", [
        {"compute": "a", "to": "a + 1", "from": "a - 1"},
    ]]]});
    let next = |key: &str| serde_json::json!({"compute": key, "to": format!("{key} + 1"), "from": format!("{key} - 1")});
    check_puts(
        &guarded(
            "guards on a and b, then a successor",
            serde_json::json!([doubled_if_big, next_if_b_big, next("a")]),
        ),
        &[(
            serde_json::json!({"a": 4, "b": 2, "c": 3}),
            serde_json::json!({"a": 3, "b": 2, "c": 3}),
        )],
    );
    check_puts(
        &guarded(
            "a successor of b, then guards on b and a",
            serde_json::json!([next("b"), next_if_b_big, doubled_if_big]),
        ),
        &[(
            serde_json::json!({"a": 8, "b": 3, "c": 3}),
            serde_json::json!({"a": 4, "b": 2, "c": 3}),
        )],
    );
    check_puts(
        &guarded(
            "a guard on b, then a successor of b",
            serde_json::json!([next_if_b_big, next("b")]),
        ),
        &[(
            serde_json::json!({"a": 1, "b": 4, "c": 3}),
            serde_json::json!({"a": 1, "b": 3, "c": 3}),
        )],
    );
}

/// A guard on a field computed from itself, read before the computation,
/// of a rewrite after one without an inverse: the unedited view and an edit
/// of the computed field are put back through the computation get ran.
#[test]
fn a_guard_read_before_a_computation_from_itself_is_decided_on_the_source() {
    let case = Case::new(serde_json::json!({
        "name": "squared, doubled under a guard on d, then a successor of d",
        "at": ROOT,
        "properties": {"b": {"type": "integer"}, "d": {"type": "integer"}},
        "transforms": [
            {"rewrite": "b", "to": "b * b"},
            {"case": [["d % 2 == 0", [{"rewrite": "b", "to": "b * 2", "from": "b / 2"}]]]},
            {"compute": "d", "to": "d + 1", "from": "d - 1"},
        ],
        "source": {"b": 4, "d": 3},
    }));
    check_puts(
        &case,
        &[(
            serde_json::json!({"b": 16, "d": 6}),
            serde_json::json!({"b": 4, "d": 5}),
        )],
    );
}

/// A field computed without an inverse from itself and another, then from
/// itself with an inverse: the second computation is not put back as a
/// field a child holds, and the unedited view puts back the source through
/// its serialization.
#[test]
fn a_computation_after_one_without_an_inverse_is_carried_back_on_the_view() {
    let case = Case::new(serde_json::json!({
        "name": "computed from b and c, then a successor of b",
        "at": ROOT,
        "properties": {"b": {"type": "integer"}, "c": {"type": "integer"}},
        "transforms": [
            {"compute": "b", "to": "c * 10 + b"},
            {"compute": "b", "to": "b + 1", "from": "b - 1"},
        ],
        "source": {"b": 4, "c": 0},
    }));
    check_puts(&case, &[]);
}

/// A field a computation or a rename writes over a child of the source holds
/// the child's source value in the complement: the serialized view, which
/// shows the field on the child, puts back the source.
#[test]
fn a_child_a_field_shadows_is_put_back_through_its_serialization() {
    let three = serde_json::json!({
        "a": {"type": "integer"}, "b": {"type": "integer"}, "c": {"type": "integer"},
    });
    let next = |key: &str| serde_json::json!({"compute": key, "to": format!("{key} + 1"), "from": format!("{key} - 1")});
    for (name, transforms) in [
        ("a from b", serde_json::json!([{"compute": "a", "to": "b"}])),
        (
            "a from b, inverted as if from a",
            serde_json::json!([{"compute": "a", "to": "b + 1", "from": "a - 1"}]),
        ),
        (
            "a from a and b",
            serde_json::json!([{"compute": "a", "to": "a + b", "from": "a - b"}]),
        ),
        (
            "a successor, then a from b",
            serde_json::json!([next("a"), {"compute": "a", "to": "b + 1", "from": "a - 1"}]),
        ),
        (
            "a successor, a renamed to b, b successor",
            serde_json::json!([next("a"), {"rename": "a", "as": "b"}, next("b")]),
        ),
    ] {
        let case = Case::new(serde_json::json!({
            "name": name,
            "at": ROOT,
            "properties": three,
            "transforms": transforms,
            "source": {"a": 1, "b": 2, "c": 3},
        }));
        check_puts(&case, &[]);
    }
}

/// A rewrite whose inverse reads the root by its id: an edit of an item is
/// carried back through the inverse evaluated in the tree.
#[test]
fn an_inverse_reading_another_element_by_id_is_evaluated_in_the_tree() {
    let case = Case::new(serde_json::json!({
        "name": "a shifted by the arcs out of the root",
        "properties": {
            "t": {"type": "integer"},
            "items": {"type": "array", "items": {"type": "ref", "ref": "#it"}},
        },
        "defs": {"it": {"type": "object", "properties": {
            "a": {"type": "integer"}, "b": {"type": "integer"},
        }}},
        "programs": {"com.example.note#it": [
            {"rewrite": "a", "to": "a + edge_count(0)", "from": "a - edge_count(0)"},
        ]},
        "source": {"t": 1, "items": [{"a": 1, "b": 2}, {"a": 3, "b": 4}]},
    }));
    check_puts(
        &case,
        &[(
            serde_json::json!({"t": 1, "items": [{"a": 8, "b": 2}, {"a": 5, "b": 4}]}),
            serde_json::json!({"t": 1, "items": [{"a": 6, "b": 2}, {"a": 3, "b": 4}]}),
        )],
    );
}

/// The operations of the programs below, by name.
fn swept_operations() -> Vec<(&'static str, Json)> {
    let compute = |key: &str, to: &str, from: Option<&str>| {
        from.map_or_else(
            || serde_json::json!({"compute": key, "to": to}),
            |from| serde_json::json!({"compute": key, "to": to, "from": from}),
        )
    };
    let rewrite = |key: &str, to: &str, from: Option<&str>| {
        from.map_or_else(
            || serde_json::json!({"rewrite": key, "to": to}),
            |from| serde_json::json!({"rewrite": key, "to": to, "from": from}),
        )
    };
    vec![
        ("cf+1", compute("a", "a + 1", Some("a - 1"))),
        ("cf*2", compute("a", "a * 2", Some("a / 2"))),
        ("cf*3", compute("a", "a * 3", Some("a / 3"))),
        ("cf-b", compute("a", "a + b", Some("a - b"))),
        ("cf=b", compute("a", "b", None)),
        ("cf=b+1inv", compute("a", "b + 1", Some("a - 1"))),
        ("ae+5", rewrite("a", "a + 5", Some("a - 5"))),
        ("ae*2", rewrite("a", "a * 2", Some("a / 2"))),
        ("ae%4", rewrite("a", "a % 4", None)),
        ("rn ca", serde_json::json!({"rename": "c", "as": "a"})),
        ("rn ab", serde_json::json!({"rename": "a", "as": "b"})),
        (
            "g b>3 cf+1",
            serde_json::json!({"case": [["b > 3", [compute("a", "a + 1", Some("a - 1"))]]]}),
        ),
        (
            "g a>3 cf*2",
            serde_json::json!({"case": [["a > 3", [compute("a", "a * 2", Some("a / 2"))]]]}),
        ),
        ("cfb+1", compute("b", "b + 1", Some("b - 1"))),
        (
            "g b>100 cf=b",
            serde_json::json!({"case": [["b > 100", [compute("a", "b", None)]]]}),
        ),
        ("add a=7", serde_json::json!({"add": "a", "value": 7})),
        ("add c=7", serde_json::json!({"add": "c", "value": 7})),
    ]
}

/// Every operation alone, every sequence of two distinct operations, and
/// every sequence of three distinct operations at least two of them
/// computations or guards.
fn programs_of_one_to_three(operations: &[(&'static str, Json)]) -> Vec<Vec<usize>> {
    let names: Vec<usize> = (0..operations.len()).collect();
    let computed =
        |at: &usize| operations[*at].0.starts_with("cf") || operations[*at].0.starts_with('g');
    let mut programs: Vec<Vec<usize>> = Vec::new();
    for first in &names {
        programs.push(vec![*first]);
        for second in &names {
            if second == first {
                continue;
            }
            programs.push(vec![*first, *second]);
            for third in &names {
                let program = vec![*first, *second, *third];
                if third != first
                    && third != second
                    && program.iter().filter(|at| computed(at)).count() >= 2
                {
                    programs.push(program);
                }
            }
        }
    }
    programs
}

/// The view as shown, then edited at every integer of the record (the first
/// item's, for a list) by 1, 2 and 7.
fn unedited_and_edited(shown: &Json, item: bool) -> Vec<Json> {
    let mut views = vec![shown.clone()];
    let first = if item { &shown["items"][0] } else { shown };
    for (key, value) in first.as_object().unwrap() {
        let Some(value) = value.as_i64() else {
            continue;
        };
        for by in [1, 2, 7] {
            let mut edited = shown.clone();
            let at = if item {
                &mut edited["items"][0]
            } else {
                &mut edited
            };
            at[key] = serde_json::json!(value + by);
            views.push(edited);
        }
    }
    views
}

/// Every program of one to three of the operations above (three only with
/// at least two computations or guards), at the root and at an item of a
/// list, over five sources, one without `c` and one without `a`, each view put back unedited
/// and edited at every integer of the record by 1, 2 and 7: put satisfies
/// `PutGet` and `GetPut`.
#[test]
fn put_back_or_refuse_over_every_program_of_these_operations() {
    let operations = swept_operations();
    let records = [
        serde_json::json!({"a": 1, "b": 2, "c": 3}),
        serde_json::json!({"a": -3, "b": 5, "c": 0}),
        serde_json::json!({"a": 4, "b": 4, "c": 7}),
        serde_json::json!({"a": 2, "b": 9}),
        serde_json::json!({"b": 5, "c": 200}),
    ];
    let three = serde_json::json!({
        "a": {"type": "integer"}, "b": {"type": "integer"}, "c": {"type": "integer"},
    });
    let programs = programs_of_one_to_three(&operations);
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for program in &programs {
        let transforms: Vec<Json> = program.iter().map(|at| operations[*at].1.clone()).collect();
        for item in [false, true] {
            for record in &records {
                let case = if item {
                    Case::new(serde_json::json!({
                        "name": "item",
                        "properties": {
                            "t": {"type": "integer"},
                            "items": {"type": "array", "items": {"type": "ref", "ref": "#it"}},
                        },
                        "defs": {"it": {"type": "object", "properties": three}},
                        "programs": {"com.example.note#it": transforms},
                        "source": {"t": 1, "items": [record, {"a": 2, "b": 1, "c": 1}]},
                    }))
                } else {
                    Case::new(serde_json::json!({
                        "name": "root", "at": ROOT, "properties": three,
                        "transforms": transforms, "source": record,
                    }))
                };
                let source = case.source();
                let Ok((view, complement)) = get(&case.lens, &source) else {
                    continue;
                };
                let views = unedited_and_edited(&case.write(&view), item);
                for (index, put_view) in views.iter().enumerate() {
                    *counts.entry("puts").or_default() += 1;
                    let names: Vec<&str> = program.iter().map(|at| operations[*at].0).collect();
                    let Ok(found) = case.put_json(put_view, &complement) else {
                        if index == 0 {
                            failures.push(format!(
                                "GetPut refused: {names:?} over {}",
                                case.json["source"]
                            ));
                        } else {
                            *counts.entry("edits refused").or_default() += 1;
                        }
                        continue;
                    };
                    let (again, _) = get(&case.lens, &case.read(&found)).unwrap();
                    if case.write(&again) != *put_view {
                        failures.push(format!(
                            "PutGet: {names:?} over {source} at {put_view}: {found}",
                            source = case.json["source"]
                        ));
                    }
                    if index == 0 && found != case.json["source"] {
                        failures.push(format!(
                            "GetPut: {names:?} over {source}: {found}",
                            source = case.json["source"]
                        ));
                    }
                }
            }
        }
    }
    report(&failures);
    assert_eq!(
        counts,
        std::collections::BTreeMap::from([("edits refused", 115_301), ("puts", 233_350)])
    );
}

/// Programs that rename a field onto a key at which the source, or an item of
/// it, holds a child: the unedited view of each source, serialized, put back
/// through the complement `get` takes gives back the source, and every edit
/// put back satisfies `PutGet` as read back.
#[test]
fn renames_onto_a_child_put_back_their_source() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/child_rewrites/renames_onto_a_child.json"
    );
    let rows: Vec<Json> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for row in rows {
        let case = Case::raw(row.clone());
        let name = text(&row["name"]);
        let (view, complement) = get(&case.lens, &case.source()).unwrap();
        if case.write(&view) != row["view"] {
            failures.push(format!("{name}: get shows {}", case.write(&view)));
        }
        match case.put_json(&row["view"], &complement) {
            Ok(found) if found == row["source"] => {
                *counts.entry("source given back").or_default() += 1;
            }
            Ok(found) => failures.push(format!("{name}: put {found}, not the source")),
            Err(error) => failures.push(format!("{name}: refused as {error}")),
        }
        for edited in row["views"].as_array().unwrap() {
            match case.put_json(edited, &complement) {
                Ok(found) => {
                    let (again, _) = get(&case.lens, &case.read(&found)).unwrap();
                    if case.write(&again) != *edited {
                        failures.push(format!(
                            "{name} at {edited}: put {found}, which shows {}",
                            case.write(&again)
                        ));
                    }
                    *counts.entry("edits put back").or_default() += 1;
                }
                Err(_) => *counts.entry("edits refused").or_default() += 1,
            }
        }
    }
    report(&failures);
    assert_eq!(
        counts,
        std::collections::BTreeMap::from([("edits refused", 2), ("source given back", 5)])
    );
}

/// Every source of the cases and of the program sweep.
fn corpus() -> Vec<(String, Case, WInstance)> {
    let mut corpus = Vec::new();
    for case in Case::all() {
        let source = case.source();
        corpus.push((case.name().to_owned(), case, source));
    }
    let operations = swept_operations();
    let records = [
        serde_json::json!({"a": 1, "b": 2, "c": 3}),
        serde_json::json!({"a": -3, "b": 5, "c": 0}),
        serde_json::json!({"a": 4, "b": 4, "c": 7}),
        serde_json::json!({"a": 2, "b": 9}),
        serde_json::json!({"b": 5, "c": 200}),
    ];
    let three = serde_json::json!({
        "a": {"type": "integer"}, "b": {"type": "integer"}, "c": {"type": "integer"},
    });
    for program in programs_of_one_to_three(&operations) {
        let transforms: Vec<Json> = program.iter().map(|at| operations[*at].1.clone()).collect();
        let names: Vec<&str> = program.iter().map(|at| operations[*at].0).collect();
        for record in &records {
            let case = Case::new(serde_json::json!({
                "name": format!("{names:?} over {record}"), "at": ROOT, "properties": three,
                "transforms": transforms, "source": record,
            }));
            let source = case.source();
            corpus.push((case.name().to_owned(), case, source));
        }
    }
    corpus
}

/// The restoration lemma, the one proof obligation on `get`: for every
/// source that satisfies its schema's declarations and that `get` takes a
/// view and complement of, the source put restores
/// from them reading the view as it holds it has a `get` that gives back
/// both. With the gate, this is what makes put give back every source no
/// other shares its view and complement with.
#[test]
fn the_restoration_lemma_holds_for_every_source_of_the_corpus() {
    let mut failures = Vec::new();
    let mut held = 0;
    for (name, case, source) in corpus() {
        let Ok((view, complement)) = get(&case.lens, &source) else {
            continue;
        };
        match lens::gate::restore_as_held(&case.lens, &view, &complement)
            .and_then(|restored| get(&case.lens, &restored).map(|got| (restored, got)))
        {
            Ok((restored, (again, taken))) => {
                if case.write(&again) != case.write(&view)
                    || !lens::gate::gives_back(&complement, &taken)
                {
                    failures.push(format!(
                        "{name}: restored {}, whose get does not give back the view and complement",
                        case.write(&restored)
                    ));
                } else {
                    held += 1;
                }
            }
            Err(error) => failures.push(format!("{name}: no source restored: {error}")),
        }
    }
    report(&failures);
    assert_eq!(held, 12_559);
}

/// `GetPut` through this release's complement, on every route: put of the
/// unedited view of every source of the corpus, in memory and serialized,
/// gives back the source, except where the view's serialization drops what
/// the view holds, which the serialized route refuses.
#[test]
fn put_gives_back_every_source_of_the_corpus_on_every_route() {
    let mut failures = Vec::new();
    let mut failures_of_the_serialization = Vec::new();
    let mut given_back = 0;
    for (name, case, source) in corpus() {
        let Ok((view, complement)) = get(&case.lens, &source) else {
            continue;
        };
        let expected = case.write(&source);
        let routes = [
            (
                "in memory",
                put(&case.lens, &view, &complement).map(|found| case.write(&found)),
            ),
            ("serialized", case.put_json(&case.write(&view), &complement)),
        ];
        // A view whose serialization drops what the view holds, which put
        // of the view read back refuses in memory too.
        let lossy = put(&case.lens, &case.read(&case.write(&view)), &complement).is_err();
        for (route, found) in routes {
            match found {
                Ok(found) if found == expected => given_back += 1,
                Err(_) if route == "serialized" && lossy => {
                    failures_of_the_serialization.push(name.clone());
                }
                Ok(found) => failures.push(format!("{name} {route}: put {found}")),
                Err(error) => failures.push(format!("{name} {route}: refused as {error}")),
            }
        }
    }
    report(&failures);
    assert_eq!(given_back, 25_116);
    assert_eq!(
        failures_of_the_serialization,
        ["blob", "record with a discriminator"]
    );
}

/// A list of three records whose program carries `a` back through an
/// inverse, and the view `get` takes of it.
fn a_list_of_records() -> Case {
    let item = serde_json::json!({"a": {"type": "integer"}, "b": {"type": "integer"}});
    Case::new(serde_json::json!({
        "name": "list",
        "properties": {
            "t": {"type": "integer"},
            "items": {"type": "array", "items": {"type": "ref", "ref": "#it"}},
        },
        "defs": {"it": {"type": "object", "properties": item}},
        "programs": {"com.example.note#it": [{"rewrite": "a", "to": "a + 1", "from": "a - 1"}]},
        "source": {"t": 1, "items": [{"a": 1, "b": 10}, {"a": 2, "b": 20}, {"a": 3, "b": 30}]},
    }))
}

/// A fault in the structure of every candidate put proposes, an arc out of
/// its order among its siblings, a discriminator no view shows on the root
/// or on an item, a node or an edge of a graph removed, is refused on every
/// route: tree put of the view in memory, put of its JSON, and graph put.
#[test]
fn every_route_refuses_a_fault_in_the_structure_of_the_source() {
    use lens::fault::{GraphFault, faults, with_fault, with_graph_fault};
    let case = a_list_of_records();
    let source = case.source();
    let (view, complement) = get(&case.lens, &source).unwrap();
    let shown = case.write(&view);
    assert_eq!(
        put(&case.lens, &view, &complement)
            .ok()
            .map(|found| case.write(&found)),
        Some(case.json["source"].clone())
    );
    assert_eq!(
        case.put_json(&shown, &complement).ok(),
        Some(case.json["source"].clone())
    );
    let mut admitted = Vec::new();
    let tree_faults: [(&str, lens::fault::Fault); 4] = [
        ("forged schema root", faults::forged_schema_root),
        ("swapped arcs", faults::swapped_arcs),
        (
            "forged root discriminator",
            faults::forged_root_discriminator,
        ),
        (
            "forged item discriminator",
            faults::forged_item_discriminator,
        ),
    ];
    for (name, fault) in tree_faults {
        if let Ok(found) = with_fault(fault, || put(&case.lens, &view, &complement)) {
            admitted.push(format!("{name}, in memory: {}", case.write(&found)));
        }
        if let Ok(found) = with_fault(fault, || case.put_json(&shown, &complement)) {
            admitted.push(format!("{name}, serialized: {found}"));
        }
    }
    let graph = panproto_core::inst::GInstance::from_wtype(&source).unwrap();
    let (graph_view, graph_complement) = lens::graph_lens::get(&case.lens, &graph).unwrap();
    assert!(lens::graph_lens::put(&case.lens, &graph_view, &graph_complement).is_ok());
    let graph_faults: [(&str, GraphFault); 4] = [
        ("moved graph integer", faults::moved_graph_integer),
        ("dropped graph node", faults::dropped_graph_node),
        ("dropped graph edge", faults::dropped_graph_edge),
        (
            "forged graph discriminator",
            faults::forged_graph_discriminator,
        ),
    ];
    for (name, fault) in graph_faults {
        if with_graph_fault(fault, || {
            lens::graph_lens::put(&case.lens, &graph_view, &graph_complement)
        })
        .is_ok()
        {
            admitted.push(format!("{name}, graph"));
        }
    }
    assert_eq!(admitted, Vec::<String>::new());
}

/// A source that violates its schema's declarations is outside the
/// restoration lemma and `GetPut` (definition 11 of the lens chapter): get
/// takes its view, and put, which reads the declarations on the source it
/// restores, refuses the unedited view, in memory and through JSON.
#[test]
fn put_refuses_the_view_of_a_source_that_lacks_a_required_field() {
    let mut case = Case::new(serde_json::json!({
        "name": "required",
        "properties": {"t": {"type": "integer"}, "u": {"type": "integer"}},
        "programs": {},
        "source": {"u": 2},
    }));
    let lexicon = serde_json::json!({"lexicon": 1, "id": "com.example.note", "defs": {
        "main": {"type": "record", "key": "any", "record": {
            "type": "object", "required": ["t"],
            "properties": {"t": {"type": "integer"}, "u": {"type": "integer"}},
        }},
    }});
    let schema: Schema = panproto_protocols::parse_schema_bundle("atproto", &[lexicon]).unwrap();
    case.lens.compiled.surviving_verts = schema.vertices.keys().cloned().collect();
    case.lens.compiled.surviving_edges = schema.edges.keys().cloned().collect();
    case.lens.src_schema = schema.clone();
    case.lens.tgt_schema = schema;
    let (view, complement) = get(&case.lens, &case.source()).unwrap();
    let missing = |error: &lens::LensError| {
        matches!(
            error,
            lens::LensError::PutDomain(found)
                if matches!(&**found, PutDomainError::MissingRequiredCell { field, .. } if field == "t")
        )
    };
    let in_memory = put(&case.lens, &view, &complement);
    assert!(in_memory.as_ref().is_err_and(missing), "{in_memory:?}");
    let serialized = case.put_json(&case.write(&view), &complement);
    assert!(serialized.as_ref().is_err_and(missing), "{serialized:?}");
}

/// A view whose schema root is not its root's vertex is outside the image of
/// get, and a candidate whose schema root no view shows does not reproduce
/// the view: put refuses both, in memory and through JSON.
#[test]
fn put_refuses_a_schema_root_the_view_does_not_show() {
    use lens::fault::{faults, with_fault};
    let nested = Case::new(serde_json::json!({
        "name": "nested",
        "properties": {
            "t": {"type": "integer"},
            "u": {"type": "integer"},
            "items": {"type": "array", "items": {"type": "ref", "ref": "#it"}},
            "inner": {"type": "ref", "ref": "#in"},
        },
        "defs": {
            "it": {"type": "object", "properties": {"a": {"type": "integer"}, "b": {"type": "integer"}}},
            "in": {"type": "object", "properties": {"t": {"type": "integer"}, "u": {"type": "integer"}}},
        },
        "programs": {},
        "source": {"t": 1, "u": 2, "items": [{"a": 1, "b": 10}, {"a": 2, "b": 20}], "inner": {"t": 5, "u": 6}},
    }));
    let mut admitted = Vec::new();
    for case in [a_list_of_records(), nested] {
        let (view, complement) = get(&case.lens, &case.source()).unwrap();
        let shown = case.write(&view);
        for other in ["com.example.note#it", "nowhere"] {
            let mut edited = view.clone();
            edited.schema_root = other.into();
            if let Ok(found) = put(&case.lens, &edited, &complement) {
                admitted.push(format!(
                    "{}, view at {other}: {}",
                    case.name(),
                    case.write(&found)
                ));
            }
        }
        for (what, fault) in [
            ("forged", faults::forged_schema_root as lens::fault::Fault),
            ("misplaced", faults::misplaced_schema_root),
        ] {
            if let Ok(found) = with_fault(fault, || put(&case.lens, &view, &complement)) {
                admitted.push(format!(
                    "{}, {what}, in memory: {}",
                    case.name(),
                    case.write(&found)
                ));
            }
            if let Ok(found) = with_fault(fault, || case.put_json(&shown, &complement)) {
                admitted.push(format!("{}, {what}, serialized: {found}", case.name()));
            }
        }
    }
    assert_eq!(admitted, Vec::<String>::new());
}

/// A graph view holds no field on a child: where the view shows a field of
/// the root computed from its child of that column, a candidate whose child
/// holds the field's value in place of its own, and whose get computes no
/// field, does not reproduce the view, and graph put refuses it.
#[test]
fn graph_put_refuses_a_field_moved_onto_a_child() {
    use lens::fault::{faults, with_graph_fault};
    let case = Case::new(serde_json::json!({
        "name": "guarded",
        "properties": {"a": {"type": "integer"}, "b": {"type": "integer"}},
        "programs": {ROOT: [{"case": [["a < 2", [{"compute": "a", "to": "a + 1", "from": "a - 1"}]]]}]},
        "source": {"a": 1, "b": 3},
    }));
    let graph = panproto_core::inst::GInstance::from_wtype(&case.source()).unwrap();
    let (view, complement) = lens::graph_lens::get(&case.lens, &graph).unwrap();
    let root = view.nodes().keys().copied().min().unwrap();
    assert_eq!(
        view.node(root).unwrap().extra_fields.get("a"),
        Some(&Value::Int(2))
    );
    let child = view
        .nodes()
        .values()
        .find(|node| node.anchor.as_str() == "com.example.note:body.a")
        .unwrap();
    assert_eq!(child.value, Some(FieldPresence::Present(Value::Int(1))));
    assert!(lens::graph_lens::put(&case.lens, &view, &complement).is_ok());
    let found = with_graph_fault(faults::moved_graph_integer, || {
        lens::graph_lens::put(&case.lens, &view, &complement)
    });
    assert!(found.is_err(), "put {found:?}");
}

/// A childless child of the root may be shown by the root's field of its
/// column only where it carries nothing beyond its value and that value is
/// the field's: a candidate that folds a leaf carrying annotations, a
/// discriminator or a position into the root's field, or that unfolds the
/// root's field over a child holding another value, does not reproduce the
/// view, and put refuses it.
#[test]
fn put_refuses_a_fold_that_loses_part_of_a_child() {
    use lens::fault::{faults, with_fault};
    let case = a_list_of_records();
    let (view, complement) = get(&case.lens, &case.source()).unwrap();
    let root = view.root;
    let leaf = view
        .arcs
        .iter()
        .find(|(parent, _, edge)| *parent == root && edge.name.as_deref() == Some("t"))
        .map(|(_, child, _)| *child)
        .unwrap();
    let edited = |edit: &dyn Fn(&mut WInstance)| {
        let mut edited = view.clone();
        edit(&mut edited);
        edited
    };
    let annotated = edited(&|tree| {
        tree.nodes
            .get_mut(&leaf)
            .unwrap()
            .annotations
            .insert("note".into(), Value::Str("keep me".into()));
    });
    let discriminated = edited(&|tree| {
        tree.nodes.get_mut(&leaf).unwrap().discriminator = Some("com.example.note#it".into());
    });
    let positioned = edited(&|tree| {
        tree.nodes.get_mut(&leaf).unwrap().position = Some(7);
    });
    let shadowed = edited(&|tree| {
        tree.nodes
            .get_mut(&root)
            .unwrap()
            .extra_fields
            .insert("t".into(), Value::Int(1));
        tree.nodes.get_mut(&leaf).unwrap().value = Some(FieldPresence::Present(Value::Int(99)));
    });
    let mut admitted = Vec::new();
    for (what, edited, fault) in [
        (
            "annotated",
            &annotated,
            faults::folded_leaf as lens::fault::Fault,
        ),
        ("discriminated", &discriminated, faults::folded_leaf),
        ("positioned", &positioned, faults::folded_leaf),
        ("shadowed", &shadowed, faults::unfolded_field),
    ] {
        assert!(
            put(&case.lens, edited, &complement).is_ok(),
            "{what}, without the fault"
        );
        if let Ok(found) = with_fault(fault, || put(&case.lens, edited, &complement)) {
            admitted.push(format!("{what}: {}", case.write(&found)));
        }
    }
    assert_eq!(admitted, Vec::<String>::new());
}

/// Faults injected into every candidate put proposes, on every route of
/// put that ends with the gate: a route returns a source only where `get` of
/// it, as the route hands it back, shows the view the route was given, as
/// the strict comparison of the law checker, independent of the gate's,
/// finds it, or as it differs only where a bare leaf stands for its
/// parent's field ([`folds_alone`]).
#[test]
fn every_route_ends_with_the_gate_under_injected_faults() {
    use lens::fault::{Fault, faults, with_fault};
    use lens::lens_shape::{LensShape, TreeShape};
    let injected: [(&str, Fault); 10] = [
        ("moved integer", faults::moved_integer),
        ("added field", faults::added_field),
        ("dropped child", faults::dropped_child),
        ("swapped arcs", faults::swapped_arcs),
        (
            "forged root discriminator",
            faults::forged_root_discriminator,
        ),
        (
            "forged item discriminator",
            faults::forged_item_discriminator,
        ),
        ("forged schema root", faults::forged_schema_root),
        ("misplaced schema root", faults::misplaced_schema_root),
        ("folded leaf", faults::folded_leaf),
        ("unfolded field", faults::unfolded_field),
    ];
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    let list = a_list_of_records();
    let list_source = list.source();
    let cases = corpus().into_iter().step_by(7).chain(std::iter::once((
        "list".to_owned(),
        list,
        list_source,
    )));
    for (name, case, source) in cases {
        let Ok((view, complement)) = get(&case.lens, &source) else {
            continue;
        };
        let shown = case.write(&view);
        let view_index = TreeShape::synth_index(&view, &complement);
        for (fault, corrupt) in injected {
            let in_memory = with_fault(corrupt, || put(&case.lens, &view, &complement));
            let outcome = in_memory.map_or("refused", |found| {
                let (again, taken) = get(&case.lens, &found).unwrap();
                let again_index = TreeShape::synth_index(&again, &taken);
                if TreeShape::divergence(&view, &view_index, &again, &again_index).is_some()
                    && !folds_alone(&case, &view, &again)
                {
                    failures.push(format!(
                        "{name}, {fault}, in memory: put {}",
                        case.write(&found)
                    ));
                }
                "put back"
            });
            *counts
                .entry(format!("{fault}: in memory, {outcome}"))
                .or_default() += 1;
            match with_fault(corrupt, || case.put_json(&shown, &complement)) {
                Ok(found) => {
                    let (again, _) = get(&case.lens, &case.read(&found)).unwrap();
                    if case.write(&again) != shown {
                        failures.push(format!("{name}, {fault}, serialized: put {found}"));
                    }
                    *counts
                        .entry(format!("{fault}: serialized, put back"))
                        .or_default() += 1;
                }
                Err(_) => {
                    *counts
                        .entry(format!("{fault}: serialized, refused"))
                        .or_default() += 1;
                }
            }
        }
        graph_route_under_injected_faults(&name, &case, &source, &mut failures, &mut counts);
    }
    report(&failures);
    assert_eq!(counts, faults_counted());
}

/// How often each route puts back or refuses under each fault of
/// [`every_route_ends_with_the_gate_under_injected_faults`].
fn faults_counted() -> std::collections::BTreeMap<String, usize> {
    [
        ("added field: in memory, refused", 1_794),
        ("added field: serialized, refused", 1_794),
        ("dropped child: in memory, refused", 1_794),
        ("dropped child: serialized, put back", 150),
        ("dropped child: serialized, refused", 1_644),
        ("dropped graph edge: graph, refused", 1_794),
        ("dropped graph node: graph, refused", 1_794),
        ("folded leaf: in memory, refused", 1_794),
        ("folded leaf: serialized, put back", 1_730),
        ("folded leaf: serialized, refused", 64),
        ("forged graph discriminator: graph, refused", 1_794),
        ("forged item discriminator: in memory, put back", 1_792),
        ("forged item discriminator: in memory, refused", 2),
        ("forged item discriminator: serialized, put back", 1_792),
        ("forged item discriminator: serialized, refused", 2),
        ("forged root discriminator: in memory, refused", 1_794),
        ("forged root discriminator: serialized, refused", 1_794),
        ("forged schema root: in memory, refused", 1_794),
        ("forged schema root: serialized, refused", 1_794),
        ("misplaced schema root: in memory, put back", 1_792),
        ("misplaced schema root: in memory, refused", 2),
        ("misplaced schema root: serialized, put back", 1_792),
        ("misplaced schema root: serialized, refused", 2),
        ("moved graph integer: graph, put back", 4),
        ("moved graph integer: graph, refused", 1_790),
        ("moved integer: in memory, put back", 4),
        ("moved integer: in memory, refused", 1_790),
        ("moved integer: serialized, put back", 690),
        ("moved integer: serialized, refused", 1_104),
        ("swapped arcs: in memory, put back", 1_792),
        ("swapped arcs: in memory, refused", 2),
        ("swapped arcs: serialized, put back", 1_792),
        ("swapped arcs: serialized, refused", 2),
        ("unfolded field: in memory, put back", 1_794),
        ("unfolded field: serialized, put back", 1_794),
    ]
    .into_iter()
    .map(|(fault, count)| (fault.to_owned(), count))
    .collect()
}

/// Whether `again` differs from `view` only where definition 10 of the
/// lens chapter lets a childless child stand for its parent's field,
/// checked apart from the gate: the two serialize alike, hold the same root
/// and schema root, and every node one holds and the other does not is a
/// leaf that is the only one of its column, carries nothing beyond its
/// value, and whose parent holds the field of its column in the other. A
/// node both hold has the same anchor, discriminator, position, shape,
/// annotations and children, and the same value, but where the parent
/// holds the field of its column in `again` and not in `view`, under which
/// get leaves its own value on the child.
fn folds_alone(case: &Case, view: &WInstance, again: &WInstance) -> bool {
    let column = |edge: &panproto_core::schema::Edge| {
        edge.name
            .as_deref()
            .unwrap_or_else(|| edge.tgt.as_str())
            .to_owned()
    };
    let parent_of = |tree: &WInstance, id: u32| {
        tree.arcs
            .iter()
            .find(|(_, child, _)| *child == id)
            .map(|(parent, _, edge)| (*parent, column(edge)))
    };
    let children = |tree: &WInstance, id: u32| {
        tree.arcs
            .iter()
            .filter(|(parent, _, _)| *parent == id)
            .map(|(_, child, edge)| (*child, column(edge)))
            .collect::<Vec<_>>()
    };
    let holds = |tree: &WInstance, id: u32, key: &str| {
        tree.nodes
            .get(&id)
            .is_some_and(|node| node.extra_fields.contains_key(key))
    };
    let stands_for_field = |tree: &WInstance, other: &WInstance, id: u32| {
        let node = &tree.nodes[&id];
        let Some((parent, key)) = parent_of(tree, id) else {
            return false;
        };
        children(tree, id).is_empty()
            && children(tree, parent)
                .iter()
                .filter(|(_, named)| *named == key)
                .count()
                == 1
            && node.discriminator.is_none()
            && node.position.is_none()
            && node.annotations.is_empty()
            && (node.value.is_none() || node.extra_fields.is_empty())
            && holds(other, parent, &key)
            && !holds(tree, parent, &key)
    };
    if case.write(view) != case.write(again)
        || view.root != again.root
        || view.schema_root != again.schema_root
    {
        return false;
    }
    let only = |tree: &WInstance, other: &WInstance| {
        tree.nodes
            .keys()
            .filter(|id| !other.nodes.contains_key(id))
            .all(|&id| stands_for_field(tree, other, id))
    };
    if !only(view, again) || !only(again, view) {
        return false;
    }
    let shared = |tree: &WInstance, id: u32| {
        children(tree, id)
            .into_iter()
            .filter(|(child, _)| view.nodes.contains_key(child) && again.nodes.contains_key(child))
            .collect::<Vec<_>>()
    };
    // A field one holds and the other does not: the other holds a child of
    // its column, which the serializations, equal, show alike.
    let fields_alike = |put: &panproto_core::inst::Node,
                        got: &panproto_core::inst::Node,
                        id: u32| {
        put.extra_fields
            .keys()
            .chain(got.extra_fields.keys())
            .all(
                |key| match (put.extra_fields.get(key), got.extra_fields.get(key)) {
                    (Some(a), Some(b)) => a == b,
                    (None, Some(_)) => children(view, id).iter().any(|(_, named)| named == key),
                    (Some(_), None) => children(again, id).iter().any(|(_, named)| named == key),
                    (None, None) => true,
                },
            )
    };
    view.nodes.iter().all(|(&id, put)| {
        let Some(got) = again.nodes.get(&id) else {
            return true;
        };
        let hidden = parent_of(view, id)
            .is_some_and(|(parent, key)| holds(again, parent, &key) && !holds(view, parent, &key));
        put.anchor == got.anchor
            && put.discriminator == got.discriminator
            && put.position == got.position
            && put.shape == got.shape
            && put.annotations == got.annotations
            && shared(view, id) == shared(again, id)
            && fields_alike(put, got, id)
            && (hidden || put.value == got.value)
    })
}

/// Graph put of the graph form of `source` under each graph fault: put
/// returns a source only where graph `get` of it shows the view, as the law
/// checker's strict comparison finds it.
fn graph_route_under_injected_faults(
    name: &str,
    case: &Case,
    source: &WInstance,
    failures: &mut Vec<String>,
    counts: &mut std::collections::BTreeMap<String, usize>,
) {
    use lens::fault::{GraphFault, faults, with_graph_fault};
    use lens::lens_shape::{GraphShape, LensShape};
    let injected: [(&str, GraphFault); 4] = [
        ("moved graph integer", faults::moved_graph_integer),
        ("dropped graph node", faults::dropped_graph_node),
        ("dropped graph edge", faults::dropped_graph_edge),
        (
            "forged graph discriminator",
            faults::forged_graph_discriminator,
        ),
    ];
    let Ok(graph) = panproto_core::inst::GInstance::from_wtype(source) else {
        return;
    };
    let Ok((view, complement)) = lens::graph_lens::get(&case.lens, &graph) else {
        return;
    };
    let view_index = GraphShape::synth_index(&view, &complement);
    for (fault, corrupt) in injected {
        let found = with_graph_fault(corrupt, || {
            lens::graph_lens::put(&case.lens, &view, &complement)
        });
        let outcome = found.map_or("refused", |found| {
            let shown = lens::graph_lens::get(&case.lens, &found).is_ok_and(|(again, taken)| {
                let again_index = GraphShape::synth_index(&again, &taken);
                GraphShape::divergence(&view, &view_index, &again, &again_index).is_none()
            });
            if !shown {
                failures.push(format!(
                    "{name}, {fault}, graph: put a source not showing the view"
                ));
            }
            "put back"
        });
        *counts
            .entry(format!("{fault}: graph, {outcome}"))
            .or_default() += 1;
    }
}

/// One operation of a drawn program over `keys`: a computation of a key
/// from itself with an inverse or from another key, a rewrite with or
/// without an inverse, a rename, a default, a drop or a guard.
fn drawn_operation(keys: &[&'static str]) -> impl proptest::strategy::Strategy<Value = Json> {
    use proptest::strategy::Strategy;

    let key = proptest::sample::select(keys.to_vec());
    (0_u8..9, key.clone(), key.clone(), -3_i64..4, key).prop_map(
        |(kind, at, other, by, guard)| {
            let compute = |to: String, from: Option<String>| {
                from.map_or_else(
                    || serde_json::json!({"compute": at, "to": to}),
                    |from| serde_json::json!({"compute": at, "to": to, "from": from}),
                )
            };
            match kind {
                0 => compute(format!("{at} + {by}"), Some(format!("{at} - {by}"))),
                1 => compute(format!("{other} + {by}"), None),
                2 => compute(format!("{other} + 1"), Some(format!("{at} - 1"))),
                3 => serde_json::json!({"rewrite": at, "to": format!("{at} * 2"), "from": format!("{at} / 2")}),
                4 => serde_json::json!({"rewrite": at, "to": format!("{at} % 4")}),
                5 => serde_json::json!({"rename": at, "as": other}),
                6 => serde_json::json!({"add": at, "value": by}),
                7 => serde_json::json!({"drop": at}),
                _ => serde_json::json!({"case": [[format!("{guard} > {by}"), [compute(format!("{at} + 1"), Some(format!("{at} - 1")))]]]}),
            }
        },
    )
}

/// `PutGet` of an edit of every integer `view` shows, by one, serialized
/// and in memory through the view read back and aligned to `complement`.
fn check_drawn_edits(
    case: &Case,
    view: &WInstance,
    complement: &Complement,
    what: &str,
    failures: &mut Vec<String>,
    counts: &mut std::collections::BTreeMap<&'static str, usize>,
) {
    let shown = case.write(view);
    for (key, value) in shown.as_object().unwrap() {
        let Some(value) = value.as_i64() else {
            continue;
        };
        let mut edited = shown.clone();
        edited[key] = serde_json::json!(value + 1);
        let serialized = case.put_json(&edited, complement);
        if let Ok(found) = &serialized {
            *counts.entry("serialized edits put back").or_default() += 1;
            let (again, _) = get(&case.lens, &case.read(found)).unwrap();
            if case.write(&again) != edited {
                failures.push(format!("PutGet serialized: {what} at {edited}: {found}"));
            }
        } else {
            *counts.entry("serialized edits refused").or_default() += 1;
        }
        let aligned = lens::align_view_to_complement(&case.lens, &case.read(&edited), complement)
            .map_err(|error| error.to_string());
        let in_memory = aligned.clone().and_then(|aligned| {
            put(&case.lens, &aligned, complement).map_err(|error| error.to_string())
        });
        if let Ok(found) = in_memory {
            *counts.entry("in-memory edits put back").or_default() += 1;
            let (again, _) = get(&case.lens, &found).unwrap();
            if case.write(&again) != edited {
                failures.push(format!(
                    "PutGet in memory: {what} at {edited}: {}",
                    case.write(&found)
                ));
            }
        } else {
            *counts.entry("in-memory edits refused").or_default() += 1;
            // A view read from JSON holds as children the record's own
            // fields; put restores the source's shape from the complement, so
            // in memory it refuses such a view where get of that shape shows
            // the field on the record, and the serialized put reads it.
            if serialized.is_ok() {
                *counts
                    .entry("in-memory refused, serialized put back")
                    .or_default() += 1;
            }
        }
    }
}

/// Programs and sources drawn at random from a fixed seed: up to four
/// operations over the keys `a`, `b`, `c` and `k` (see [`drawn_operation`]),
/// over sources holding each key as a child, as a field of the record, as
/// both, or not at all. For each, the restoration lemma, `GetPut` in memory
/// and, where the record holds no field of its own, serialized, and
/// `PutGet` of an edit of every integer the view shows, in memory and
/// serialized.
#[test]
fn drawn_programs_and_sources_satisfy_the_laws_on_every_route() {
    use proptest::strategy::{Strategy, ValueTree};
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

    const DRAWS: usize = 3000;
    let keys = ["a", "b", "c", "k"];
    // Each key: 0 absent, 1 a child, 2 a field of the record, 3 both.
    let holding = proptest::collection::vec((0_u8..4, -5_i64..6), 4);
    let draw = (
        proptest::collection::vec(drawn_operation(&keys), 1..5),
        holding,
    );
    let mut runner = TestRunner::new_with_rng(
        Config::default(),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let four = serde_json::json!({
        "a": {"type": "integer"}, "b": {"type": "integer"},
        "c": {"type": "integer"}, "k": {"type": "integer"},
    });
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for _ in 0..DRAWS {
        let (transforms, holding) = draw.new_tree(&mut runner).unwrap().current();
        let mut children = serde_json::Map::new();
        let mut fields = std::collections::HashMap::new();
        for (key, (how, value)) in keys.iter().zip(&holding) {
            if how % 2 == 1 {
                children.insert((*key).to_owned(), serde_json::json!(value));
            }
            if *how >= 2 {
                fields.insert((*key).to_owned(), Value::Int(value + 10));
            }
        }
        let case = Case::new(serde_json::json!({
            "name": "drawn", "at": ROOT, "properties": four,
            "transforms": transforms, "source": Json::Object(children),
        }));
        let mut source = case.source();
        let root = source.root;
        source.nodes.get_mut(&root).unwrap().extra_fields = fields.clone();
        let what = format!("{transforms:?} over {holding:?}");
        let Ok((view, complement)) = get(&case.lens, &source) else {
            *counts.entry("get refused").or_default() += 1;
            continue;
        };
        *counts.entry("drawn").or_default() += 1;
        match lens::gate::restore_as_held(&case.lens, &view, &complement)
            .and_then(|restored| get(&case.lens, &restored))
        {
            Ok((again, taken))
                if case.write(&again) == case.write(&view)
                    && lens::gate::gives_back(&complement, &taken) => {}
            _ => failures.push(format!("restoration lemma: {what}")),
        }
        match put(&case.lens, &view, &complement) {
            Ok(found)
                if found.nodes.len() == source.nodes.len()
                    && case.write(&found) == case.write(&source)
                    && found.nodes[&found.root].extra_fields == fields => {}
            found => failures.push(format!(
                "GetPut in memory: {what}: {:?}",
                found.map(|found| case.write(&found))
            )),
        }
        if fields.is_empty() {
            match case.put_json(&case.write(&view), &complement) {
                Ok(found) if found == case.write(&source) => {}
                found => failures.push(format!("GetPut serialized: {what}: {found:?}")),
            }
        }
        check_drawn_edits(&case, &view, &complement, &what, &mut failures, &mut counts);
    }
    report(&failures);
    assert_eq!(
        counts,
        std::collections::BTreeMap::from([
            ("drawn", 2_221),
            ("get refused", 779),
            ("in-memory edits put back", 1_069),
            ("in-memory edits refused", 6_148),
            ("in-memory refused, serialized put back", 2_348),
            ("serialized edits put back", 3_108),
            ("serialized edits refused", 4_109),
        ])
    );
}
