// xtask binaries are repository-task scripts; the workspace's
// pedantic / nursery / unwrap-used / expect-used denials are
// over-zealous for a script that prints an error and exits on every
// failure path anyway.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::uninlined_format_args,
    clippy::manual_assert,
    clippy::missing_const_for_fn
)]

//! Test Rust code blocks in `book/src/**/*.md` via `rustdoc --test`.
//!
//! Every Rust fence must compile. The driver rejects `rust,ignore` so API drift
//! cannot hide behind an opt-out; schematic listings belong in `text` fences.
//!
//! Cargo can build a dependency twice with different features, once for
//! a build script and once for the examples. Give rustdoc the stub library
//! and import its re-exports so the examples use the same crate instances
//! as the panproto libraries, regardless of Cargo's message order.
//!
//! Run from the repo root:
//!
//! ```sh
//! cargo run -p xtask --bin test-book
//! ```
//!
//! An optional path fragment, matched against each file's path below
//! `book/src/`, restricts the run to the matching files:
//!
//! ```sh
//! cargo run -p xtask --bin test-book -- correctness/lenses
//! ```

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Deserialize;

fn main() {
    let filter = std::env::args().nth(1);
    let repo_root = repo_root();
    let book_src = repo_root.join("book").join("src");
    let stub = repo_root.join("crates").join("book-doctest-stub");
    if !stub.exists() {
        eprintln!(
            "test-book: stub crate not found at {} \u{2014} create it before running.",
            stub.display()
        );
        std::process::exit(2);
    }

    eprintln!("test-book: building book-doctest-stub");
    let mut child = Command::new("cargo")
        .current_dir(&repo_root)
        .args([
            "build",
            "-p",
            "book-doctest-stub",
            "--message-format=json",
            "--quiet",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn cargo build");
    let mut json_out = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut json_out)
        .expect("read cargo json output");
    let status = child.wait().expect("wait cargo");
    if !status.success() {
        eprintln!("test-book: cargo build -p book-doctest-stub failed");
        std::process::exit(1);
    }

    let artifacts = collect_artifacts(&json_out).unwrap_or_else(|error| {
        eprintln!("test-book: {error}");
        std::process::exit(1);
    });

    let mut total = 0usize;
    let mut failed: Vec<String> = Vec::new();
    let mut disallowed = 0usize;
    let mut blocks = collect_blocks(&book_src);
    if let Some(fragment) = &filter {
        blocks.retain(|block| path_matches(&book_src, &block.file, fragment));
    }
    for block in &blocks {
        if block.ignored {
            disallowed += 1;
            failed.push(format!(
                "{}\n`rust,ignore` is not allowed in the book; make the block compile or label schematic code as `text`.\n",
                block.label(),
            ));
            continue;
        }
        total += 1;
        match run_block(&repo_root, block, &artifacts) {
            Ok(()) => {
                println!("ok    {}", block.label());
            }
            Err(detail) => {
                println!("FAIL  {}", block.label());
                failed.push(format!("{}\n{}\n", block.label(), detail));
            }
        }
    }

    println!();
    println!(
        "test-book: {total} block(s) tested, {} failed, {disallowed} disallowed",
        failed.len(),
    );
    if !failed.is_empty() {
        for f in &failed {
            println!("---");
            println!("{f}");
        }
        std::process::exit(1);
    }
}

/// Locate the repo root from the current working directory by walking
/// up until a directory containing `Cargo.toml` and `book/` is found.
fn repo_root() -> PathBuf {
    let mut p = std::env::current_dir().expect("cwd");
    loop {
        if p.join("Cargo.toml").is_file() && p.join("book").is_dir() {
            return p;
        }
        if !p.pop() {
            panic!("could not locate repo root from cwd");
        }
    }
}

/// One Rust block in the book.
struct Block {
    file: PathBuf,
    /// 1-based line where the opening fence sits.
    line: usize,
    /// `ignore`, `no_run`, `should_panic`, `edition2024`, etc.
    attrs: Vec<String>,
    /// Whether the block should be skipped entirely.
    ignored: bool,
    /// The block body, *with* hidden `# ` lines preserved (rustdoc
    /// strips them at render time).
    body: String,
}

impl Block {
    fn label(&self) -> String {
        format!("{}:{}", self.file.display(), self.line)
    }
}

/// Whether the file's path below `book_src`, written with `/`, contains `fragment`.
fn path_matches(book_src: &Path, file: &Path, fragment: &str) -> bool {
    let relative = file.strip_prefix(book_src).unwrap_or(file);
    relative
        .to_string_lossy()
        .replace('\\', "/")
        .contains(fragment)
}

fn collect_blocks(book_src: &Path) -> Vec<Block> {
    let mut blocks = Vec::new();
    walk_md(book_src, &mut |path| {
        let text = fs::read_to_string(path).expect("read md");
        let mut lines = text.lines().enumerate();
        while let Some((i, line)) = lines.next() {
            let Some(rest) = line.strip_prefix("```") else {
                continue;
            };
            // Only Rust blocks: the fence info-string starts with
            // `rust` and is followed by either nothing, whitespace,
            // or a comma. `rust,ignore` and `rust,no_run` count;
            // `rusty` does not.
            let is_rust = rest == "rust" || rest.starts_with("rust,") || rest.starts_with("rust ");
            if !is_rust {
                continue;
            }
            let attrs: Vec<String> = rest
                .strip_prefix("rust")
                .map(|s| {
                    s.split(',')
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let ignored = attrs.iter().any(|a| a == "ignore");

            let mut body = String::new();
            for (_, body_line) in lines.by_ref() {
                if body_line == "```" {
                    break;
                }
                body.push_str(body_line);
                body.push('\n');
            }
            blocks.push(Block {
                file: path.to_path_buf(),
                line: i + 1,
                attrs,
                ignored,
                body,
            });
        }
    });
    blocks
}

fn walk_md<F: FnMut(&Path)>(dir: &Path, f: &mut F) {
    for entry in fs::read_dir(dir).expect("read_dir") {
        let entry = entry.expect("entry");
        let path = entry.path();
        if path.is_dir() {
            walk_md(&path, f);
        } else if path.extension().and_then(|s| s.to_str()) == Some("md") {
            f(&path);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Artifacts {
    stub: PathBuf,
    dirs: BTreeSet<PathBuf>,
}

/// Only the stub is an extern. Rustc resolves its dependencies by crate
/// identity, searching every directory Cargo reported for this build.
fn collect_artifacts(json: &str) -> Result<Artifacts, &'static str> {
    #[derive(Deserialize)]
    struct Artifact {
        reason: String,
        target: Target,
        filenames: Vec<PathBuf>,
    }
    #[derive(Deserialize)]
    struct Target {
        name: String,
    }

    let mut stub = None;
    let mut dirs = BTreeSet::new();
    for line in json.lines() {
        let Ok(a) = serde_json::from_str::<Artifact>(line) else {
            continue;
        };
        if a.reason != "compiler-artifact" {
            continue;
        }
        for path in a.filenames {
            if let Some(dir) = path.parent() {
                dirs.insert(dir.to_path_buf());
            }
            if a.target.name == "book_doctest_stub"
                && path.extension().is_some_and(|ext| ext == "rlib")
            {
                if stub.is_some() {
                    return Err("Cargo reported multiple book-doctest-stub libraries");
                }
                stub = Some(path);
            }
        }
    }
    Ok(Artifacts {
        stub: stub.ok_or("Cargo did not report the book-doctest-stub library")?,
        dirs,
    })
}

/// Invoke rustdoc on a single block, preserving its fence attributes and hidden lines.
fn run_block(repo_root: &Path, block: &Block, artifacts: &Artifacts) -> Result<(), String> {
    // Write a markdown file containing only this Rust block; rustdoc
    // accepts markdown and handles hidden-line (`# `) semantics.
    let tmp = repo_root
        .join("target")
        .join("book-doctest-tmp")
        .join(format!(
            "{}_L{}.md",
            block
                .file
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("block"),
            block.line,
        ));
    if let Some(parent) = tmp.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir: {e}"))?;
    }
    let attr_string = if block.attrs.is_empty() {
        String::new()
    } else {
        format!(",{}", block.attrs.join(","))
    };
    let md = format!(
        "```rust{attr_string}\n# use book_doctest_stub::*;\n{}```\n",
        block.body
    );
    fs::write(&tmp, &md).map_err(|e| format!("write tmp md: {e}"))?;

    let mut cmd = Command::new("rustdoc");
    cmd.arg("--test").arg("--edition=2024");
    let mut spec = OsString::from("book_doctest_stub=");
    spec.push(&artifacts.stub);
    cmd.arg("--extern").arg(spec);
    for dir in &artifacts.dirs {
        let mut path: OsString = "dependency=".into();
        path.push(dir);
        cmd.arg("-L").arg(path);
    }
    cmd.arg(&tmp);

    let output = cmd.output().map_err(|e| format!("spawn rustdoc: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        return Err(format!("{stderr}\n{stdout}"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_fragment_is_matched_below_the_book_source() {
        let root = Path::new("repo/book/src");
        let file = root.join("correctness").join("lenses.md");
        assert!(path_matches(root, &file, "correctness/len"));
        assert!(!path_matches(root, &file, "proofs/len"));
        assert!(!path_matches(root, &file, "book/src"));
    }

    #[test]
    fn duplicate_dependencies_in_either_order_resolve_through_the_stub() {
        let host = r#"{"reason":"compiler-artifact","target":{"name":"serde_json"},"filenames":["host/libserde_json-a.rmeta"]}"#;
        let target = r#"{"reason":"compiler-artifact","target":{"name":"serde_json"},"filenames":["target/libserde_json-b.rmeta"]}"#;
        let stub = r#"{"reason":"compiler-artifact","target":{"name":"book_doctest_stub"},"filenames":["out/libbook_doctest_stub.rlib","meta/libbook_doctest_stub.rmeta"]}"#;
        let expected = Artifacts {
            stub: "out/libbook_doctest_stub.rlib".into(),
            dirs: ["host", "target", "out", "meta"].map(PathBuf::from).into(),
        };
        for order in [[host, target, stub], [target, host, stub]] {
            assert_eq!(collect_artifacts(&order.join("\n")).unwrap(), expected);
        }
        assert!(collect_artifacts(host).is_err());
        assert!(collect_artifacts(&[stub, stub].join("\n")).is_err());
    }
}
