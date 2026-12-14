//! The CDDL reader against the CDDL corpus.
//!
//! Every document under `cddl/upstream` (the CDDL examples of RFC 8610,
//! RFC 9165 and RFC 9682, carved out of the RFC texts as `UPSTREAM.md`
//! records) must read, and its canonical text must read back as the same
//! schema and write as the same text, unless `cddl/MANIFEST` lists it with
//! the refusal it draws. Every case under `cddl/invalid`, written from one
//! rule of the RFCs and listed in the MANIFEST, must be refused with that
//! refusal at that rule. A case that does not pass is a declared limit
//! listed in `cddl-limits.txt`, and the test checks the list is exactly the
//! set of failing cases.

#![cfg(feature = "tree-sitter")]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use panproto_io::data_schema::cddl::{CddlErrorKind, read_cddl, write_cddl};

fn corpus() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/conformance")
}

fn read(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn listing(dir: &str) -> Vec<String> {
    let path = corpus().join("cddl").join(dir);
    let mut names: Vec<String> = std::fs::read_dir(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .filter_map(Result::ok)
        .map(|e| format!("{dir}/{}", e.file_name().to_string_lossy()))
        .collect();
    names.sort();
    names
}

/// The outcome of one upstream document that must read: `None` when it
/// passes.
fn upstream_case(name: &str) -> Option<String> {
    let schema = match read_cddl(&read(&corpus().join("cddl").join(name))) {
        Ok(reading) => reading.schema,
        Err(error) => return Some(format!("refused: {error}")),
    };
    let text = match write_cddl(&schema) {
        Ok(text) => text,
        Err(error) => return Some(format!("write refused: {error}")),
    };
    let again = match read_cddl(text.as_bytes()) {
        Ok(again) => again.schema,
        Err(error) => return Some(format!("canonical text refused: {error}\n{text}")),
    };
    if panproto_schema::canonical_bytes(&again) != panproto_schema::canonical_bytes(&schema) {
        return Some(format!("canonical text reads as another schema\n{text}"));
    }
    if write_cddl(&again).ok().as_deref() != Some(text.as_str()) {
        return Some("canonical text is not a fixed point".into());
    }
    None
}

/// The MANIFEST lines: file, rule, refusal class.
fn manifest() -> Vec<(String, String, String)> {
    String::from_utf8(read(&corpus().join("cddl/MANIFEST")))
        .unwrap_or_default()
        .lines()
        .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let fields: Vec<&str> = l.split('\t').collect();
            (
                fields[0].to_owned(),
                fields[1].to_owned(),
                fields[2].to_owned(),
            )
        })
        .collect()
}

/// The class of a refusal: the variant, with the construct or the lexical
/// rule for the two that carry one.
fn class(kind: &CddlErrorKind) -> String {
    match kind {
        CddlErrorKind::NotRead(what) => format!("NotRead({what:?})"),
        CddlErrorKind::Lexical(what) => format!("Lexical({what:?})"),
        other => format!("{other:?}")
            .split(['(', ' ', '{'])
            .next()
            .unwrap_or_default()
            .to_owned(),
    }
}

#[test]
fn cddl_corpus_cases_pass_or_are_declared_limits() {
    let cases = manifest();
    let mut failing = BTreeMap::new();
    let upstream = listing("upstream");
    assert_eq!(upstream.len(), 31, "the upstream corpus has 31 documents");
    for name in &upstream {
        if cases.iter().any(|(file, ..)| file == name) {
            continue;
        }
        if let Some(outcome) = upstream_case(name) {
            failing.insert(name.clone(), outcome);
        }
    }
    assert_eq!(cases.len(), 26, "the MANIFEST lists 26 refusals");
    for (file, rule, expected) in &cases {
        match read_cddl(&read(&corpus().join("cddl").join(file))) {
            Ok(_) => {
                failing.insert(file.clone(), "read".into());
            }
            Err(error) if error.rule == *rule && class(&error.kind) == *expected => {}
            Err(error) => {
                failing.insert(
                    file.clone(),
                    format!(
                        "refused as {} at {:?}: {error}",
                        class(&error.kind),
                        error.rule
                    ),
                );
            }
        }
    }
    let declared: BTreeMap<String, String> =
        String::from_utf8(read(&corpus().join("cddl-limits.txt")))
            .unwrap_or_default()
            .lines()
            .filter(|l| !l.starts_with('#') && !l.trim().is_empty())
            .filter_map(|l| l.split_once('\t'))
            .map(|(case, limit)| (case.to_owned(), limit.to_owned()))
            .collect();
    let failing_cases: Vec<&String> = failing.keys().collect();
    let declared_cases: Vec<&String> = declared.keys().collect();
    assert_eq!(
        failing_cases, declared_cases,
        "failing cases differ from the declared limits: {failing:#?}"
    );
}

/// Every invalid case is listed in the MANIFEST, so no case is skipped.
#[test]
fn every_invalid_cddl_case_is_listed() {
    let mut listed: Vec<String> = manifest()
        .into_iter()
        .map(|(file, ..)| file)
        .filter(|f| f.starts_with("invalid/"))
        .collect();
    listed.sort();
    let files = listing("invalid");
    assert_eq!(files, listed);
    assert_eq!(files.len(), 22);
}
