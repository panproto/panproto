//! A project resolves cross-file imports by the rules it is given.

use std::path::Path;

use panproto_project::ProjectBuilder;
use panproto_project::resolve::{ResolveRule, default_rules};

fn two_files(builder: &mut ProjectBuilder) -> Result<(), Box<dyn std::error::Error>> {
    builder.add_file(
        Path::new("src/utils.ts"),
        b"export function add(a: number, b: number): number { return a + b; }\n",
    )?;
    builder.add_file(
        Path::new("src/main.ts"),
        b"import { add } from './utils';\nadd(1, 2);\n",
    )?;
    Ok(())
}

fn edges_of_kind(project: &panproto_project::ProjectSchema, kind: &str) -> usize {
    project
        .schema
        .edges
        .keys()
        .filter(|e| e.kind.as_ref() == kind)
        .count()
}

#[test]
fn the_default_rules_resolve_and_report_the_import() -> Result<(), Box<dyn std::error::Error>> {
    let mut builder = ProjectBuilder::new();
    assert_eq!(builder.resolve_rules(), default_rules().as_slice());
    two_files(&mut builder)?;
    let project = builder.build()?;
    assert!(!project.resolved_imports.is_empty());
    assert_eq!(
        edges_of_kind(&project, "imports"),
        project.resolved_imports.len()
    );
    for import in &project.resolved_imports {
        assert_eq!(import.source_file, Path::new("src/main.ts"));
        assert_eq!(import.target_file, Path::new("src/utils.ts"));
    }
    Ok(())
}

#[test]
fn custom_rules_replace_the_defaults() -> Result<(), Box<dyn std::error::Error>> {
    let uses: Vec<ResolveRule> = default_rules()
        .into_iter()
        .filter(|r| r.protocol == "typescript")
        .map(|r| ResolveRule {
            resolved_edge_kind: "uses".to_owned(),
            ..r
        })
        .collect();
    let mut builder = ProjectBuilder::new();
    builder.set_resolve_rules(uses);
    two_files(&mut builder)?;
    let project = builder.build()?;
    assert!(edges_of_kind(&project, "uses") > 0);
    assert_eq!(edges_of_kind(&project, "imports"), 0);

    let mut silent = ProjectBuilder::new();
    silent.set_resolve_rules(Vec::new());
    two_files(&mut silent)?;
    let project = silent.build()?;
    assert!(project.resolved_imports.is_empty());
    assert_eq!(edges_of_kind(&project, "imports"), 0);
    Ok(())
}

#[test]
fn a_tree_build_resolves_by_the_same_rules() -> Result<(), Box<dyn std::error::Error>> {
    let mut flat = ProjectBuilder::new();
    flat.set_resolve_rules(Vec::new());
    two_files(&mut flat)?;
    let flat_edges = flat.build()?.schema.edges.len();

    let mut tree = ProjectBuilder::new();
    tree.set_resolve_rules(Vec::new());
    two_files(&mut tree)?;
    let mut store = panproto_vcs::MemStore::new();
    let built = tree.build_tree(&mut store)?;
    let proto = panproto_vcs::project_coproduct_protocol();
    let assembled = panproto_vcs::assemble_schema(&store, &built.root_id, &proto)?;
    assert_eq!(assembled.edges.len(), flat_edges);
    Ok(())
}
