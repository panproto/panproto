#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Deterministic audit of every semantic path in the correctness manifest.
//!
//! The crate-level rustdoc table is the compile-time path audit: strict
//! rustdoc rejects any unresolved link. This test proves that the links
//! cover exactly the manifest's reference set at the recorded digest.

fn correctness_manifest_path() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/correctness_manifest.json")
}

fn documented_table_functions() -> std::collections::BTreeSet<String> {
    include_str!("../src/lib.rs")
        .lines()
        .filter(|line| line.starts_with("//! |"))
        .flat_map(|line| line.split("[`").skip(1))
        .filter_map(|tail| tail.split_once("`]").map(|(path, _)| path))
        .filter(|path| !path.contains(char::is_whitespace))
        .map(|path| format!("panproto_reference::{path}"))
        .collect()
}

#[test]
fn the_crate_table_is_exactly_the_manifest_reference_population() {
    let manifest_text = std::fs::read_to_string(correctness_manifest_path()).unwrap();
    let manifest = panproto_reference::manifest::load(&manifest_text).unwrap();
    let laws: Vec<_> = manifest
        .pages
        .values()
        .flat_map(|page| &page.laws)
        .collect();
    assert_eq!(laws.len(), 206);
    assert_eq!(
        laws.iter().map(|law| law.references.len()).sum::<usize>(),
        390
    );

    let value_io_cst_presentation = manifest.pages["value-io"]
        .laws
        .iter()
        .find(|law| law.id == "value-io.vf8-presentation-preservation-cst")
        .unwrap();
    assert_eq!(
        value_io_cst_presentation.references,
        vec![
            "panproto_reference::value_io::preserve".to_owned(),
            "panproto_reference::value_io::preserve_cst".to_owned(),
        ]
    );

    let lens_laws: Vec<_> = manifest.pages["lenses"].laws.iter().collect();
    let lens_paths: std::collections::BTreeSet<_> = lens_laws
        .iter()
        .flat_map(|law| &law.references)
        .cloned()
        .collect();
    assert_eq!(lens_laws.len(), 20);
    assert_eq!(
        lens_laws
            .iter()
            .map(|law| law.references.len())
            .sum::<usize>(),
        77,
    );
    assert_eq!(lens_paths.len(), 42);

    let expected: std::collections::BTreeSet<_> = manifest
        .pages
        .values()
        .flat_map(|page| &page.laws)
        .flat_map(|law| &law.references)
        .cloned()
        .collect();
    let documented = documented_table_functions();
    assert_eq!(expected.len(), 260);
    assert_eq!(documented.len(), 260);
    assert_eq!(documented, expected);
}

#[test]
fn lenses_law_to_public_path_incidences_are_exact() {
    let manifest_text = std::fs::read_to_string(correctness_manifest_path()).unwrap();
    let manifest = panproto_reference::manifest::load(&manifest_text).unwrap();
    let page = &manifest.pages["lenses"];
    let expected = [
        (
            "lenses.l5",
            vec![
                "panproto_reference::lens::GraphLens::check_put_domain".to_owned(),
                "panproto_reference::lens::GraphLens::put".to_owned(),
                "panproto_reference::lens::get".to_owned(),
                "panproto_reference::lens::put".to_owned(),
                "panproto_reference::lens::tree_get".to_owned(),
                "panproto_reference::lens::tree_put".to_owned(),
                "panproto_reference::lens::align_tree_view".to_owned(),
                "panproto_reference::lens::child_get".to_owned(),
                "panproto_reference::lens::child_put".to_owned(),
                "panproto_reference::lens::child_put_together".to_owned(),
                "panproto_reference::lens::child_put_solutions".to_owned(),
            ],
        ),
        (
            "lenses.l6",
            vec!["panproto_reference::lens::compose_complement".to_owned()],
        ),
        (
            "lenses.t3",
            vec!["panproto_reference::table::get".to_owned()],
        ),
        (
            "lenses.path-left-identity",
            vec![
                "panproto_reference::path::LensPath::then".to_owned(),
                "panproto_reference::path::get_path".to_owned(),
                "panproto_reference::path::put_path".to_owned(),
            ],
        ),
        (
            "lenses.path-right-identity",
            vec![
                "panproto_reference::path::LensPath::then".to_owned(),
                "panproto_reference::path::get_path".to_owned(),
                "panproto_reference::path::put_path".to_owned(),
            ],
        ),
        (
            "lenses.path-associativity",
            vec![
                "panproto_reference::path::LensPath::then".to_owned(),
                "panproto_reference::path::get_path".to_owned(),
                "panproto_reference::path::put_path".to_owned(),
            ],
        ),
        (
            "lenses.fusion-soundness",
            vec![
                "panproto_reference::path::get_path".to_owned(),
                "panproto_reference::path::put_path".to_owned(),
                "panproto_reference::lens::TreeShape::get".to_owned(),
                "panproto_reference::lens::TreeShape::put".to_owned(),
                "panproto_reference::lens::TableShape::get".to_owned(),
                "panproto_reference::lens::TableShape::put".to_owned(),
            ],
        ),
        (
            "lenses.fb-graph-square",
            vec![
                "panproto_reference::lens::graph_square".to_owned(),
                "panproto_reference::lens::graph_put_square".to_owned(),
            ],
        ),
        (
            "lenses.fb-table-square",
            vec![
                "panproto_reference::lens::table_square".to_owned(),
                "panproto_reference::lens::table_put_square".to_owned(),
                "panproto_reference::lens::relational_table_get".to_owned(),
                "panproto_reference::lens::relational_table_put".to_owned(),
            ],
        ),
    ];
    for (id, references) in expected {
        let law = page.laws.iter().find(|law| law.id == id).unwrap();
        assert_eq!(law.references, references, "unexpected references for {id}");
    }
    assert_eq!(page.laws.len(), 20);
    assert_eq!(
        page.laws
            .iter()
            .map(|law| law.references.len())
            .sum::<usize>(),
        77,
    );
    let unique_paths = page
        .laws
        .iter()
        .flat_map(|law| &law.references)
        .collect::<std::collections::BTreeSet<_>>();
    assert_eq!(unique_paths.len(), 42);
}

/// The validation page's laws and their reference paths, in manifest order.
const VALIDATION_INCIDENCES: &[(&str, &[&str])] = &[
    (
        "validation.v1",
        &[
            "panproto_reference::validation::validate",
            "panproto_reference::validation::validate_table",
            "panproto_reference::validation::validate_tree",
            "panproto_reference::validation::status",
        ],
    ),
    (
        "validation.v2",
        &["panproto_reference::validation::validate"],
    ),
    (
        "validation.v3",
        &[
            "panproto_reference::validation::witness_with_trust",
            "panproto_reference::validation::incremental_footprint",
        ],
    ),
    (
        "validation.v4",
        &[
            "panproto_reference::validation::witness_with_trust",
            "panproto_reference::validation::incremental_report",
        ],
    ),
    (
        "validation.v5",
        &["panproto_reference::validation::witness_with_trust"],
    ),
    (
        "validation.v6",
        &["panproto_reference::validation::witness_with_trust"],
    ),
    (
        "validation.v7",
        &["panproto_reference::validation::witness_with_trust"],
    ),
    (
        "validation.v8",
        &[
            "panproto_reference::validation::validate",
            "panproto_reference::validation::validate_table",
            "panproto_reference::validation::validate_tree",
        ],
    ),
    (
        "validation.v9",
        &["panproto_reference::validation::restriction_boundary"],
    ),
    (
        "validation.v10",
        &["panproto_reference::validation::validate"],
    ),
    (
        "validation.v11",
        &["panproto_reference::validation::validate"],
    ),
    (
        "validation.admission-policies",
        &["panproto_reference::validation::admits"],
    ),
    (
        "validation.key-equality-checks",
        &["panproto_reference::resolution::declared_key_equality"],
    ),
    (
        "validation.variable-binding-checks",
        &["panproto_reference::resolution::nearest_preceding"],
    ),
    (
        "validation.guard-target-set-sort-key-checks",
        &[
            "panproto_reference::keys::target_set",
            "panproto_reference::schema::validate_declarations",
        ],
    ),
    (
        "validation.index-null-match-checks",
        &[
            "panproto_reference::resolution::get",
            "panproto_reference::resolution::put",
            "panproto_reference::schema::validate_declarations",
        ],
    ),
    (
        "validation.lexical-space-advisory",
        &[
            "panproto_reference::validation::classify_selector",
            "panproto_reference::validation::lexical_space",
        ],
    ),
    (
        "validation.annotated-format-no-assertion-equivalence",
        &["panproto_reference::validation::annotated_format_parse"],
    ),
    (
        "validation.annotated-format-advisory-exactness",
        &["panproto_reference::validation::annotated_format_advisory"],
    ),
    (
        "validation.format-assertion-acceptance",
        &["panproto_reference::validation::format_assertion_acceptance"],
    ),
];

#[test]
fn validation_law_to_public_path_incidences_are_exact() {
    let manifest_text = std::fs::read_to_string(correctness_manifest_path()).unwrap();
    let manifest = panproto_reference::manifest::load(&manifest_text).unwrap();
    let page = &manifest.pages["validation"];
    let expected = VALIDATION_INCIDENCES
        .iter()
        .map(|(law, paths)| {
            (
                (*law).to_owned(),
                paths
                    .iter()
                    .map(|path| (*path).to_owned())
                    .collect::<Vec<_>>(),
            )
        })
        .collect::<Vec<_>>();
    let actual = page
        .laws
        .iter()
        .map(|law| (law.id.clone(), law.references.clone()))
        .collect::<Vec<_>>();
    assert_eq!(actual, expected);
    assert_eq!(page.laws.len(), 20);
    assert_eq!(
        page.laws
            .iter()
            .map(|law| law.references.len())
            .sum::<usize>(),
        31,
    );
}

/// One test a proof block names, as `(name, binary)`.
type NamedTest = (String, String);

/// The law retired from the manifest whose reader anchor is still published.
const RETIRED_ANCHOR: &str = "L-resolution-16";

fn json_member<'a>(
    value: &'a panproto_reference::json::Value,
    key: &str,
) -> Option<&'a panproto_reference::json::Value> {
    let panproto_reference::json::Value::Object(members) = value else {
        return None;
    };
    members
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn json_str<'a>(value: &'a panproto_reference::json::Value, key: &str) -> Option<&'a str> {
    match json_member(value, key)? {
        panproto_reference::json::Value::String(text) => Some(text),
        _ => None,
    }
}

fn json_array<'a>(
    value: &'a panproto_reference::json::Value,
    key: &str,
) -> &'a [panproto_reference::json::Value] {
    match json_member(value, key) {
        Some(panproto_reference::json::Value::Array(items)) => items,
        _ => &[],
    }
}

fn workspace_root() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// Every manifest law as `(page, law)`.
fn manifest_laws() -> Vec<(String, panproto_reference::json::Value)> {
    let manifest_text = std::fs::read_to_string(correctness_manifest_path()).unwrap();
    let manifest = panproto_reference::json::parse(&manifest_text).unwrap();
    let Some(panproto_reference::json::Value::Object(pages)) = json_member(&manifest, "pages")
    else {
        panic!("manifest.pages is not an object");
    };
    pages
        .iter()
        .flat_map(|(slug, page)| {
            json_array(page, "laws")
                .iter()
                .map(|law| (slug.clone(), law.clone()))
        })
        .collect()
}

/// Every Markdown file below `dir`, as `(path relative to dir, text)`.
fn markdown_below(dir: &std::path::Path) -> Vec<(String, String)> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else if path.extension().is_some_and(|ext| ext == "md") {
                let relative = path.strip_prefix(root).unwrap().to_str().unwrap();
                out.push((relative.to_owned(), std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// One ``- <label> test: `<name>` in `<binary>` `` line.
fn parse_test_line(line: &str) -> Option<NamedTest> {
    let (label, body) = line.strip_prefix("- ")?.split_once(": ")?;
    let (name, binary) = body
        .strip_prefix('`')?
        .strip_suffix('`')?
        .split_once("` in `")?;
    let is_name = |text: &str| {
        !text.is_empty()
            && text
                .chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "_:".contains(ch))
    };
    (label.ends_with(" test") && is_name(name) && !binary.contains('`'))
        .then(|| (name.to_owned(), binary.to_owned()))
}

/// The id of a line that is exactly `<a id="P-..."></a>`.
fn proof_anchor(line: &str) -> Option<&str> {
    line.strip_prefix("<a id=\"")?
        .strip_suffix("\"></a>")
        .filter(|id| id.starts_with("P-"))
}

/// Every proof block, keyed by its `P-*` anchor, as the list of its lines.
/// A block runs from the `## ` heading that follows its anchor line and a
/// blank line to the next `## ` heading. Repeated anchors are reported in
/// `problems`.
fn proof_blocks(
    proofs: &[(String, String)],
    problems: &mut Vec<String>,
) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut blocks = std::collections::BTreeMap::new();
    for (path, text) in proofs {
        let mut current: Option<String> = None;
        let lines: Vec<&str> = text.lines().collect();
        for (index, &line) in lines.iter().enumerate() {
            if line.starts_with("## ") {
                current = index
                    .checked_sub(2)
                    .filter(|_| lines[index - 1].is_empty())
                    .and_then(|anchor_line| proof_anchor(lines[anchor_line]))
                    .map(str::to_owned);
                if let Some(anchor) = &current
                    && blocks.insert(anchor.clone(), Vec::new()).is_some()
                {
                    problems.push(format!("{anchor}: second block in proofs/{path}"));
                }
            }
            if let Some(block) = current.as_ref().and_then(|anchor| blocks.get_mut(anchor)) {
                block.push(line.to_owned());
            }
        }
    }
    blocks
}

/// The tests listed under the block's one `### Tests` heading.
fn listed_tests(anchor: &str, block: &[String], problems: &mut Vec<String>) -> Vec<NamedTest> {
    let headings = block.iter().filter(|line| *line == "### Tests").count();
    if headings != 1 {
        problems.push(format!("{anchor}: {headings} `### Tests` headings"));
    }
    let mut named = Vec::new();
    for line in block
        .iter()
        .skip_while(|line| *line != "### Tests")
        .skip(1)
        .take_while(|line| !line.starts_with('#'))
        .filter(|line| line.starts_with("- "))
    {
        match parse_test_line(line) {
            Some(test) => named.push(test),
            None => problems.push(format!("{anchor}: malformed test line: {line}")),
        }
    }
    named
}

/// Whether a test source of `<crate>::<target>` defines the function the last
/// segment of `test` names: `tests/<target>.rs` or any file below
/// `tests/<target>/`.
fn binary_defines(workspace: &std::path::Path, binary: &str, test: &str) -> bool {
    fn any_source(path: &std::path::Path, needle: &str) -> bool {
        if path.is_dir() {
            std::fs::read_dir(path)
                .unwrap()
                .any(|entry| any_source(&entry.unwrap().path(), needle))
        } else {
            std::fs::read_to_string(path).is_ok_and(|source| source.contains(needle))
        }
    }
    let Some((krate, target)) = binary.split_once("::") else {
        return false;
    };
    let tests = workspace.join("crates").join(krate).join("tests");
    let name = test.rsplit("::").next().unwrap_or(test);
    let needle = format!("fn {name}(");
    any_source(&tests.join(format!("{target}.rs")), &needle)
        || any_source(&tests.join(target), &needle)
}

#[test]
fn proof_blocks_list_exactly_the_manifest_consumers() {
    let workspace = workspace_root();
    let proofs = markdown_below(&workspace.join("crates/panproto-reference/proofs"));
    let mut problems = Vec::new();
    let mut blocks = proof_blocks(&proofs, &mut problems);
    let laws = manifest_laws();
    assert_eq!(laws.len(), 206);
    for (_, law) in &laws {
        let id = json_str(law, "id").unwrap();
        let anchor = json_str(law, "anchor").unwrap().replacen("L-", "P-", 1);
        let consumers: std::collections::BTreeSet<NamedTest> = json_array(law, "consumers")
            .iter()
            .map(|consumer| {
                (
                    json_str(consumer, "test").unwrap().to_owned(),
                    json_str(consumer, "binary").unwrap().to_owned(),
                )
            })
            .collect();
        for (test, binary) in &consumers {
            if binary.contains("::") && !binary_defines(&workspace, binary, test) {
                problems.push(format!("{id}: `{test}` is not defined in `{binary}`"));
            }
        }
        let Some(block) = blocks.remove(&anchor) else {
            problems.push(format!("{id}: no block carries the anchor {anchor}"));
            continue;
        };
        let named: std::collections::BTreeSet<NamedTest> =
            listed_tests(&anchor, &block, &mut problems)
                .into_iter()
                .collect();
        for (test, binary) in named.difference(&consumers) {
            problems.push(format!(
                "{id} ({anchor}): lists `{test}` in `{binary}`, which is not a consumer"
            ));
        }
        for (test, binary) in consumers.difference(&named) {
            problems.push(format!(
                "{id} ({anchor}): does not list consumer `{test}` in `{binary}`"
            ));
        }
    }
    for anchor in blocks.keys() {
        problems.push(format!("{anchor}: a proof block for no manifest law"));
    }
    assert!(
        problems.is_empty(),
        "proof pages differ from the manifest:\n{}",
        problems.join("\n")
    );
}

#[test]
fn every_law_anchor_is_on_one_reader_page() {
    let workspace = workspace_root();
    let pages = markdown_below(&workspace.join("book/src/correctness"));
    let redirects = std::fs::read_to_string(workspace.join("book/book.toml")).unwrap();
    let laws = manifest_laws();
    let anchors = laws
        .iter()
        .map(|(slug, law)| (slug.as_str(), json_str(law, "anchor").unwrap()))
        .chain([("resolution", RETIRED_ANCHOR)]);
    let mut problems = Vec::new();
    for (slug, anchor) in anchors {
        let forms = [format!("{{#{anchor}}}"), format!("id=\"{anchor}\"")];
        let holders: Vec<&str> = pages
            .iter()
            .flat_map(|(path, text)| {
                let count: usize = forms.iter().map(|form| text.matches(form).count()).sum();
                std::iter::repeat_n(path.as_str(), count)
            })
            .collect();
        let [page] = holders.as_slice() else {
            problems.push(format!(
                "{anchor}: {} occurrences {holders:?}",
                holders.len()
            ));
            continue;
        };
        if *page != format!("{slug}.md") {
            let target = page.trim_end_matches(".md");
            let redirect =
                format!("\"/correctness/{slug}.html#{anchor}\" = \"{target}.html#{anchor}\"");
            if !redirects.contains(&redirect) {
                problems.push(format!("{anchor}: book.toml lacks {redirect}"));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "reader anchors are wrong:\n{}",
        problems.join("\n")
    );
}
