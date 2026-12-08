//! YAML is read through one route.
//!
//! The format readers of `panproto-io` read YAML through the shared YAML
//! route (`config::tree::read_yaml`, over the tree-sitter YAML grammar), so
//! no configuration or API format has a YAML parser of its own. This test
//! checks it at the source: `panproto-protocols` depends on no YAML parsing
//! crate, and in `panproto-io` the YAML parsing crate is named only by the
//! module of the shared route that decodes the scalars of the YAML grammar.

use std::path::{Path, PathBuf};

/// The YAML parsing crates of the dependency graph, as source names them.
const YAML_CRATES: &[&str] = &["yaml_serde", "serde_yaml", "yaml_rust", "saphyr"];

/// The modules of `panproto-io` that may name a YAML parsing crate: the
/// shared YAML route's CST extraction, which decodes a YAML scalar's text.
const SHARED_ROUTE: &[&str] = &["cst_extract.rs"];

fn crate_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| panic!("panproto-io has a parent directory"))
        .join(name)
}

fn rust_files(dir: &Path, found: &mut Vec<PathBuf>) {
    let entries =
        std::fs::read_dir(dir).unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()));
    for entry in entries {
        let path = entry
            .unwrap_or_else(|e| panic!("reading {}: {e}", dir.display()))
            .path();
        if path.is_dir() {
            rust_files(&path, found);
        } else if path.extension().is_some_and(|x| x == "rs") {
            found.push(path);
        }
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

#[test]
fn panproto_protocols_depends_on_no_yaml_parser() {
    let manifest = read(&crate_dir("panproto-protocols").join("Cargo.toml"));
    for name in YAML_CRATES {
        let spelled = name.replace('_', "-");
        assert!(
            !manifest.contains(name) && !manifest.contains(&spelled),
            "panproto-protocols depends on the YAML parser {name}"
        );
    }
}

#[test]
fn only_the_shared_yaml_route_names_a_yaml_parser() {
    let src = crate_dir("panproto-io").join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    files.sort();
    let mut offenders = Vec::new();
    for file in &files {
        let relative = file
            .strip_prefix(&src)
            .unwrap_or_else(|e| panic!("{} is under src: {e}", file.display()));
        if SHARED_ROUTE
            .iter()
            .any(|allowed| relative == Path::new(allowed))
        {
            continue;
        }
        let text = read(file);
        for name in YAML_CRATES {
            if text.contains(&format!("{name}::")) || text.contains(&format!("use {name}")) {
                offenders.push(format!("{} names {name}", relative.display()));
            }
        }
    }
    assert!(
        offenders.is_empty(),
        "YAML is parsed outside the shared route: {offenders:?}"
    );
}
