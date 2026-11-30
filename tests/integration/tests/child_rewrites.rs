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
use panproto_core::lens::{self, Complement, Lens, check_get_put, check_put_get, get, put};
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

/// Programs and sources with the view, the complement and the put release
/// 0.78.0 gave, and a source differing in one child that gives the same
/// view and complement there, where 0.78.0 found one.
fn complements_0_78_0() -> Vec<Json> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/child_rewrites/complements_0_78_0.json"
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
        lens::gate::put_serialized(&self.lens, &self.protocol, view, complement).map_err(|error| {
            match error {
                lens::gate::SerializedPutError::Lens(error) => error,
                other => lens::LensError::ComplementMismatch {
                    detail: other.to_string(),
                },
            }
        })
    }

    /// A case of the seventh review's fixture: its programs are the
    /// operations themselves, as `serde` writes them.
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

    /// The complement recorded in the case under `key`, bound to this lens.
    fn stored_complement(&self, key: &str) -> Complement {
        let mut complement: Complement = serde_json::from_value(self.json[key].clone()).unwrap();
        complement.identity = Some(
            self.lens
                .identity(panproto_core::inst::ComplementShape::WType),
        );
        complement
    }

    /// The complement release 0.78.0 took of the source, bound to this lens.
    fn recorded_complement(&self) -> Complement {
        let mut complement: Complement =
            serde_json::from_value(self.json["complement_0_78_0"].clone()).unwrap();
        complement.identity = Some(
            self.lens
                .identity(panproto_core::inst::ComplementShape::WType),
        );
        complement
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
    assert_eq!(puts, 259);
    report(&failures);
}

/// The edits of a view that change only values its root's children hold,
/// put as edits of those nodes.
#[test]
fn a_view_edited_in_memory_puts_back_the_expected_source() {
    let mut failures = Vec::new();
    let (mut edited_in_memory, mut other) = (0, 0);
    for case in Case::all() {
        let (view, complement) = get(&case.lens, &case.source()).unwrap();
        for expected in case.json["puts"].as_array().unwrap() {
            let Some(edited) = edited_in_place(&case, &view, &expected["view"]) else {
                other += 1;
                continue;
            };
            edited_in_memory += 1;
            let found = put(&case.lens, &edited, &complement);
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
    assert_eq!((edited_in_memory, other), (197, 62));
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

/// The complement is the one release 0.78.0 took, byte for byte, except in
/// the cases that record what put needs and 0.78.0 did not record.
#[test]
fn the_complement_is_recorded_as_before_where_it_suffices() {
    let mut failures = Vec::new();
    let (mut same, mut more) = (0, 0);
    for case in Case::all() {
        let (_, complement) = get(&case.lens, &case.source()).unwrap();
        let before = case.recorded_complement();
        let bytes = |complement: &Complement| rmp_serde::to_vec(complement).unwrap();
        let identical = bytes(&complement) == bytes(&before)
            && serde_json::to_string(&complement).unwrap()
                == serde_json::to_string(&before).unwrap();
        if identical != (case.json["same_complement"] == true) {
            failures.push(format!(
                "{}: {} against {}",
                case.name(),
                serde_json::to_string(&complement).unwrap(),
                serde_json::to_string(&before).unwrap()
            ));
        }
        if identical {
            same += 1;
        } else {
            more += 1;
        }
        // Nothing recorded before is lost.
        for (id, value) in &before.original_values {
            assert_eq!(complement.original_values.get(id), Some(value));
        }
        for (id, fields) in &before.original_extra_fields {
            assert_eq!(complement.original_extra_fields.get(id), Some(fields));
        }
    }
    assert!(same > 0 && more > 0, "{same} the same, {more} with more");
    report(&failures);
}

/// A complement release 0.78.0 took, stored as bytes and read back by this
/// release, puts back what this release's complement does wherever the two
/// are the same, and otherwise only sources whose view is the one put.
#[test]
fn a_complement_taken_by_0_78_0_and_stored_puts_back_through_this_release() {
    let mut failures = Vec::new();
    let (mut same, mut other) = (0, 0);
    for case in Case::all() {
        let stored = rmp_serde::to_vec(&case.recorded_complement()).unwrap();
        let earlier: Complement = rmp_serde::from_slice(&stored).unwrap();
        let source = case.source();
        let (view, complement) = get(&case.lens, &source).unwrap();
        let alike = case.json["same_complement"] == true;
        let unedited = case.json["view"].clone();
        let back = put(&case.lens, &view, &earlier).map(|restored| case.write(&restored));
        let back_json = case
            .put_json(&unedited, &earlier)
            .map_err(|error| error.to_string());
        if alike {
            same += 1;
            check(
                &mut failures,
                &format!("{} unedited", case.name()),
                &case.json["source"],
                &back.map_err(|error| error.to_string()),
            );
        } else {
            other += 1;
        }
        let mut views: Vec<(Json, Result<Json, String>)> = vec![(unedited, back_json)];
        for expected in case.json["puts"].as_array().unwrap() {
            let found = case
                .put_json(&expected["view"], &earlier)
                .map_err(|error| error.to_string());
            if alike {
                let now = case
                    .put_json(&expected["view"], &complement)
                    .map_err(|error| error.to_string());
                if found.is_ok() != now.is_ok() || found.as_ref().ok() != now.as_ref().ok() {
                    failures.push(format!(
                        "{} at {}: {found:?} through the 0.78.0 complement, {now:?} through this one",
                        case.name(),
                        expected["view"]
                    ));
                }
            }
            views.push((expected["view"].clone(), found));
        }
        for (shown, found) in views {
            if let Ok(found) = found {
                let (again, _) = get(&case.lens, &case.read(&found)).unwrap();
                if case.write(&again) != shown {
                    failures.push(format!(
                        "{} at {shown}: put {found} through the 0.78.0 complement, which shows {}",
                        case.name(),
                        case.write(&again)
                    ));
                }
            }
        }
    }
    assert_eq!((same, other), (56, 17));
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

/// A complement release 0.78.0 took, stored and read back, puts the
/// unedited view, in memory and through its serialization, back to the
/// source or refuses it: a field written over a child of the source whose
/// content that complement does not record is not put back as the child's.
/// A case whose declared inverse is not an exact inverse comes back as the
/// inverse gives it, as the upgrading notes say, and is left out.
#[test]
fn a_complement_taken_by_0_78_0_puts_the_unedited_view_back_or_refuses() {
    let mut failures = Vec::new();
    for case in Case::all() {
        if case.json["inexact_inverse"] == true {
            continue;
        }
        let stored = rmp_serde::to_vec(&case.recorded_complement()).unwrap();
        let earlier: Complement = rmp_serde::from_slice(&stored).unwrap();
        let (view, _) = get(&case.lens, &case.source()).unwrap();
        let routes = [
            put(&case.lens, &view, &earlier).map(|restored| case.write(&restored)),
            case.put_json(&case.json["view"], &earlier),
        ];
        for (route, found) in ["in memory", "serialized"].iter().zip(routes) {
            if let Ok(found) = found
                && found != case.json["source"]
            {
                failures.push(format!(
                    "{} {route}: {found} for {}",
                    case.name(),
                    case.json["source"]
                ));
            }
        }
    }
    report(&failures);
}

/// The complement release 0.78.0 takes of a source: what this release's
/// get records but for the records of clauses C2, C3 and C4, that is, the
/// value of a node only where the view shows another, its fields only where
/// the view shows others, and the edge of an arc only into a node with
/// children. Over every program and source below it is the complement the
/// 0.78.0 release takes, byte for byte.
fn as_0_78_0_took_it(view: &WInstance, complement: &Complement) -> Complement {
    let mut earlier = complement.clone();
    earlier.original_values.retain(|id, held| {
        view.nodes.get(id).is_some_and(|node| {
            serde_json::to_value(&node.value).unwrap() != serde_json::to_value(&*held).unwrap()
        })
    });
    earlier.original_extra_fields.retain(|id, held| {
        view.nodes.get(id).is_some_and(|node| {
            let canonical = |fields: &std::collections::HashMap<String, Value>| {
                fields
                    .iter()
                    .map(|(key, value)| (key.clone(), serde_json::to_value(value).unwrap()))
                    .collect::<std::collections::BTreeMap<_, _>>()
            };
            canonical(&node.extra_fields) != canonical(held)
        })
    });
    let parents: HashSet<u32> = view.arcs.iter().map(|(parent, _, _)| *parent).collect();
    earlier
        .arc_edges
        .retain(|(_, child), _| parents.contains(child));
    earlier
}

/// The operations of the programs below, by name.
fn earlier_operations() -> Vec<(&'static str, Json)> {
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
/// list, over four sources, one without `c`, each view put back unedited
/// and edited at every integer of the record by 1, 2 and 7, through this
/// release's complement and through the one 0.78.0 takes. Through either,
/// put satisfies `PutGet`; through this release's it satisfies `GetPut`;
/// through 0.78.0's it satisfies `GetPut` or refuses wherever every
/// operation has an exact inverse, and fails it only for a rewrite without
/// an inverse that maps several values to one, which the upgrading notes
/// name, or returns another source with the same view and complement, which
/// no put can tell from it. Where the program wrote no field anywhere, 0.78.0's complement
/// determines the source and put gives it back.
#[test]
fn complements_0_78_0_takes_put_back_or_refuse_over_every_program_of_these_operations() {
    let operations = earlier_operations();
    let records = [
        serde_json::json!({"a": 1, "b": 2, "c": 3}),
        serde_json::json!({"a": -3, "b": 5, "c": 0}),
        serde_json::json!({"a": 4, "b": 4, "c": 7}),
        serde_json::json!({"a": 2, "b": 9}),
    ];
    let three = serde_json::json!({
        "a": {"type": "integer"}, "b": {"type": "integer"}, "c": {"type": "integer"},
    });
    let programs = programs_of_one_to_three(&operations);
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for program in &programs {
        let transforms: Vec<Json> = program.iter().map(|at| operations[*at].1.clone()).collect();
        let exact = program
            .iter()
            .all(|at| operations[*at].0 != "cf=b" && operations[*at].0 != "ae%4");
        let without_inverse = program.iter().any(|at| operations[*at].0 == "ae%4");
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
                let earlier = as_0_78_0_took_it(&view, &complement);
                let views = unedited_and_edited(&case.write(&view), item);
                for (index, put_view) in views.iter().enumerate() {
                    for (through, used) in [("this release", &complement), ("0.78.0", &earlier)] {
                        *counts.entry("puts").or_default() += 1;
                        let Ok(found) = case.put_json(put_view, used) else {
                            if index == 0 && through == "0.78.0" {
                                *counts.entry("0.78.0 unedited refused").or_default() += 1;
                                if earlier.original_extra_fields.is_empty() {
                                    failures.push(format!(
                                        "unedited refused through 0.78.0, which wrote no field: {:?} over {}",
                                        program.iter().map(|at| operations[*at].0).collect::<Vec<_>>(),
                                        case.json["source"]
                                    ));
                                }
                            }
                            continue;
                        };
                        let (again, _) = get(&case.lens, &case.read(&found)).unwrap();
                        let names: Vec<&str> = program.iter().map(|at| operations[*at].0).collect();
                        if case.write(&again) != *put_view {
                            failures.push(format!("PutGet through {through}: {names:?} over {source} at {put_view}: {found}", source = case.json["source"]));
                        }
                        if index == 0 && found != case.json["source"] {
                            let lawful = through == "0.78.0" && !exact && without_inverse;
                            // Another source with the same view and
                            // complement: no put gives back both.
                            let (again, taken) = get(&case.lens, &case.read(&found)).unwrap();
                            let shares = through == "0.78.0"
                                && case.write(&again) == *put_view
                                && lens::gate::gives_back(used, &again, &taken);
                            if shares && !lawful {
                                *counts
                                    .entry(
                                        "0.78.0 another source with the same view and complement",
                                    )
                                    .or_default() += 1;
                            } else if lawful {
                                *counts
                                    .entry("0.78.0 GetPut through a rewrite without an inverse")
                                    .or_default() += 1;
                            } else if through == "0.78.0" {
                                // No digest tells an unedited view from an
                                // edited one, and put never proposed the
                                // source: the view is put as an edited one.
                                *counts
                                    .entry("0.78.0 unedited view put as edited, its source never proposed")
                                    .or_default() += 1;
                            } else {
                                failures.push(format!(
                                    "GetPut through {through}: {names:?} over {source}: {found}",
                                    source = case.json["source"]
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    report(&failures);
    assert_eq!(
        counts,
        std::collections::BTreeMap::from([
            ("0.78.0 GetPut through a rewrite without an inverse", 346),
            (
                "0.78.0 another source with the same view and complement",
                16
            ),
            ("0.78.0 unedited refused", 16_229),
            (
                "0.78.0 unedited view put as edited, its source never proposed",
                28
            ),
            ("puts", 432_676),
        ])
    );
}

/// A complement 0.78.0 took, with the fingerprint and identity left out,
/// which the release that reads it binds anew.
fn without_binding(complement: &Json) -> Json {
    let mut complement = complement.clone();
    let fields = complement.as_object_mut().unwrap();
    fields.remove("source_fingerprint");
    fields.remove("identity");
    complement
}

/// Through a complement 0.78.0 took, put gives back every source the view
/// and that complement determine, and refuses every serialized view another
/// source shares with it, view and complement alike, since no put satisfies
/// `GetPut` for both. Every edit put back satisfies `PutGet`, and the 0.78.0 complement is the
/// one this release's complement gives with its records of shadowed children
/// left out.
#[test]
fn complements_0_78_0_took_put_back_every_source_they_determine_and_refuse_the_others() {
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for json in complements_0_78_0() {
        let case = Case::new(json.clone());
        let name = text(&json["name"]);
        let earlier = case.recorded_complement();
        let source = case.source();
        let (view, complement) = get(&case.lens, &source).unwrap();
        if case.write(&view) != json["view"] {
            failures.push(format!("{name}: this release shows {}", case.write(&view)));
        }
        let emulated = serde_json::to_value(as_0_78_0_took_it(&view, &complement)).unwrap();
        if without_binding(&emulated) != without_binding(&json["complement_0_78_0"]) {
            failures.push(format!(
                "{name}: the complement without its records of shadowed children is {emulated}"
            ));
        }
        let routes = [
            put(&case.lens, &view, &earlier).map(|restored| case.write(&restored)),
            case.put_json(&json["view"], &earlier),
        ];
        let forced = !json["same_view_and_complement"].is_null();
        let determined_put_back = json["put_0_78_0"] == json["source"];
        // In memory this release's view holds the source child under the
        // field written over it, which determines it; serialized, the view
        // is 0.78.0's.
        for (route, found) in ["in memory", "serialized"].into_iter().zip(routes) {
            let forced = forced && route == "serialized";
            match (&found, forced) {
                (Ok(found), true) => failures.push(format!(
                    "{name} {route}: put {found}, though {} shares the view and complement",
                    json["same_view_and_complement"]
                )),
                (Ok(found), false) if *found != json["source"] => {
                    failures.push(format!("{name} {route}: put {found}"));
                }
                (Err(error), false) if determined_put_back => {
                    failures.push(format!("{name} {route}: refused as {error}"));
                }
                _ => {}
            }
        }
        let label = match (
            forced,
            determined_put_back,
            put(&case.lens, &view, &earlier).is_ok(),
        ) {
            (true, _, _) => "another source shares the view and complement",
            (false, true, _) => "determined and put back by 0.78.0",
            (false, false, true) => "determined, refused by 0.78.0, put back",
            (false, false, false) => "determined, refused by 0.78.0 and by this release",
        };
        *counts.entry(label).or_default() += 1;
        for edited in json["edits"].as_array().unwrap() {
            match case.put_json(edited, &earlier) {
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
        std::collections::BTreeMap::from([
            ("another source shares the view and complement", 33),
            ("determined and put back by 0.78.0", 49),
            ("determined, refused by 0.78.0, put back", 5),
            ("edits put back", 80),
            ("edits refused", 93),
        ])
    );
}

/// The seventh review's rows: a complement taken by 0.78.0 or by this
/// release, the unedited view, and a second source the view and complement
/// share where one exists in a box of values around the source (a key moved
/// by up to 12 or removed, or two keys moved by up to 6, or, for the string
/// `n` a computation writes over, another string). Put of the
/// serialized unedited view gives back the source where no second source
/// exists; where one does, no put can give back both, and put refuses unless
/// the second source differs in more than one child, which the gate's probe
/// does not see. Every edit put back satisfies `PutGet` as read back.
#[test]
fn the_seventh_reviews_rows_put_back_their_source_or_refuse_where_another_shares_it() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fixtures/child_rewrites/review_seventh.json"
    );
    let rows: Vec<Json> = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    for row in rows {
        let case = Case::raw(row.clone());
        let name = text(&row["name"]);
        let complement = case.stored_complement("complement");
        let found = case.put_json(&row["view"], &complement);
        let label = match (&found, row["second_source"].is_null()) {
            (Ok(found), true) if *found == row["source"] => "no second source, source given back",
            (Ok(found), true) => {
                failures.push(format!("{name}: put {found}, not the source"));
                "no second source, another source given"
            }
            (Err(error), true) => {
                failures.push(format!("{name}: refused as {error}"));
                "no second source, refused"
            }
            (Err(_), false) => "a second source, refused",
            (Ok(_), false) => "a second source more than one child away, put back",
        };
        *counts.entry(label).or_default() += 1;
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
        std::collections::BTreeMap::from([
            ("a second source more than one child away, put back", 2),
            ("a second source, refused", 7),
            ("edits put back", 5),
            ("edits refused", 4),
            ("no second source, source given back", 15),
        ])
    );
}

/// Every source of the cases, of the 0.78.0 fixture and of the program
/// sweep, with the view and complement `get` takes of it.
fn corpus() -> Vec<(String, Case, WInstance)> {
    let mut corpus = Vec::new();
    for case in Case::all() {
        let source = case.source();
        corpus.push((case.name().to_owned(), case, source));
    }
    for json in complements_0_78_0() {
        let case = Case::new(json);
        let source = case.source();
        corpus.push((case.name().to_owned(), case, source));
    }
    let operations = earlier_operations();
    let records = [
        serde_json::json!({"a": 1, "b": 2, "c": 3}),
        serde_json::json!({"a": -3, "b": 5, "c": 0}),
        serde_json::json!({"a": 4, "b": 4, "c": 7}),
        serde_json::json!({"a": 2, "b": 9}),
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
/// source `get` takes a view and complement of, the source put restores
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
                    || !lens::gate::gives_back(&complement, &again, &taken)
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
    assert_eq!(held, 11_756);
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
    assert_eq!(given_back, 23_510);
    assert_eq!(
        failures_of_the_serialization,
        ["blob", "record with a discriminator"]
    );
}

/// Faults injected into every candidate put proposes, on every tree route:
/// a route returns a source only where `get` of it, as the route hands it
/// back, shows the view the route was given.
#[test]
fn every_tree_route_ends_with_the_gate_under_injected_faults() {
    use lens::fault::{Fault, faults, with_fault};
    let injected: [(&str, Fault); 3] = [
        ("moved integer", faults::moved_integer),
        ("added field", faults::added_field),
        ("dropped child", faults::dropped_child),
    ];
    let mut failures = Vec::new();
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    for (name, case, source) in corpus().into_iter().step_by(7) {
        let Ok((view, complement)) = get(&case.lens, &source) else {
            continue;
        };
        let shown = case.write(&view);
        for (fault, corrupt) in injected {
            let in_memory = with_fault(corrupt, || put(&case.lens, &view, &complement));
            match in_memory {
                Ok(found) => {
                    let (again, _) = get(&case.lens, &found).unwrap();
                    if case.write(&again) != shown {
                        failures.push(format!(
                            "{name}, {fault}, in memory: put {}",
                            case.write(&found)
                        ));
                    }
                    *counts
                        .entry(format!("{fault}: in memory, put back"))
                        .or_default() += 1;
                }
                Err(_) => {
                    *counts
                        .entry(format!("{fault}: in memory, refused"))
                        .or_default() += 1
                }
            }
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
                        .or_default() += 1
                }
            }
        }
    }
    report(&failures);
    assert_eq!(
        counts,
        [
            ("added field: in memory, refused", 1_680),
            ("added field: serialized, refused", 1_680),
            ("dropped child: in memory, put back", 144),
            ("dropped child: in memory, refused", 1_536),
            ("dropped child: serialized, put back", 144),
            ("dropped child: serialized, refused", 1_536),
            ("moved integer: in memory, put back", 4),
            ("moved integer: in memory, refused", 1_676),
            ("moved integer: serialized, put back", 695),
            ("moved integer: serialized, refused", 985),
        ]
        .into_iter()
        .map(|(fault, count)| (fault.to_owned(), count))
        .collect::<std::collections::BTreeMap<_, _>>()
    );
}

/// Programs and sources drawn at random from a fixed seed: up to four
/// operations over the keys `a`, `b`, `c` and `k` (computations of a key
/// from itself with an inverse or from another key, rewrites with and
/// without an inverse, renames, defaults, drops and guards), over sources
/// holding each key as a child, as a field of the record, as both, or not
/// at all. For each, the restoration lemma, `GetPut` in memory and, where
/// the record holds no field of its own, serialized, and `PutGet` of an edit
/// of every integer the view shows, in memory and serialized.
#[test]
fn drawn_programs_and_sources_satisfy_the_laws_on_every_route() {
    use proptest::strategy::{Strategy, ValueTree};
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};

    const DRAWS: usize = 3000;
    let keys = ["a", "b", "c", "k"];
    let key = proptest::sample::select(keys.to_vec());
    let operation = (0_u8..9, key.clone(), key.clone(), -3_i64..4, key.clone()).prop_map(
        |(kind, at, other, by, guard)| {
            let compute = |to: String, from: Option<String>| match from {
                Some(from) => serde_json::json!({"compute": at, "to": to, "from": from}),
                None => serde_json::json!({"compute": at, "to": to}),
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
    );
    // Each key: 0 absent, 1 a child, 2 a field of the record, 3 both.
    let holding = proptest::collection::vec((0_u8..4, -5_i64..6), 4);
    let draw = (proptest::collection::vec(operation, 1..5), holding);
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
        let what = || format!("{transforms:?} over {holding:?}");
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
                    && lens::gate::gives_back(&complement, &again, &taken) => {}
            _ => failures.push(format!("restoration lemma: {}", what())),
        }
        match put(&case.lens, &view, &complement) {
            Ok(found)
                if found.nodes.len() == source.nodes.len()
                    && case.write(&found) == case.write(&source)
                    && found.nodes[&found.root].extra_fields == fields => {}
            found => failures.push(format!(
                "GetPut in memory: {}: {:?}",
                what(),
                found.map(|found| case.write(&found))
            )),
        }
        if fields.is_empty() {
            match case.put_json(&case.write(&view), &complement) {
                Ok(found) if found == case.write(&source) => {}
                found => failures.push(format!("GetPut serialized: {}: {found:?}", what())),
            }
        }
        let shown = case.write(&view);
        for (key, value) in shown.as_object().unwrap() {
            let Some(value) = value.as_i64() else {
                continue;
            };
            let mut edited = shown.clone();
            edited[key] = serde_json::json!(value + 1);
            if let Ok(found) = case.put_json(&edited, &complement) {
                *counts.entry("serialized edits put back").or_default() += 1;
                let (again, _) = get(&case.lens, &case.read(&found)).unwrap();
                if case.write(&again) != edited {
                    failures.push(format!(
                        "PutGet serialized: {} at {edited}: {found}",
                        what()
                    ));
                }
            } else {
                *counts.entry("serialized edits refused").or_default() += 1;
            }
        }
    }
    report(&failures);
    assert_eq!(
        counts,
        std::collections::BTreeMap::from([
            ("drawn", 2_221),
            ("get refused", 779),
            ("serialized edits put back", 3_107),
            ("serialized edits refused", 4_110),
        ])
    );
}
