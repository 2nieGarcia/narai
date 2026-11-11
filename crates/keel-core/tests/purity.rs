//! Architectural guard.
//!
//! keel-core must never touch a filesystem, a network, a clock, the environment, or any other
//! ambient capability. That constraint is what lets the format layer be tested exhaustively
//! without a disk, and what makes the desktop shell replaceable without rewriting the product.
//!
//! It is easy to violate by accident and invisible in review once violated, so it is a test.

use std::fs;
use std::path::PathBuf;

use regex::Regex;

fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Strip comments so prose about "the file system" is not mistaken for touching `std::fs`.
fn strip_comments(text: &str) -> String {
    let block = Regex::new(r"(?s)/\*.*?\*/").unwrap();
    let line = Regex::new(r"(?m)//.*$").unwrap();
    line.replace_all(&block.replace_all(text, " "), "")
        .into_owned()
}

fn sources() -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in fs::read_dir(crate_dir().join("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "rs") {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            out.push((name, strip_comments(&fs::read_to_string(&path).unwrap())));
        }
    }
    out
}

fn offenders(pattern: &str) -> Vec<String> {
    let re = Regex::new(pattern).unwrap();
    sources()
        .into_iter()
        .filter(|(_, code)| re.is_match(code))
        .map(|(name, _)| name)
        .collect()
}

#[test]
fn has_source_files_to_check() {
    assert!(sources().len() > 5);
}

#[test]
fn reaches_for_no_io_or_ambient_capability() {
    // Covers both `std::fs::read` and grouped imports such as `use std::{fs, io}`.
    let direct = r"\bstd::(fs|io|net|env|process|thread)\b";
    let grouped = r"\bstd::\{[^}]*\b(fs|io|net|env|process|thread)\b";
    assert_eq!(offenders(direct), Vec::<String>::new());
    assert_eq!(offenders(grouped), Vec::<String>::new());
}

#[test]
fn never_reads_the_clock() {
    let clock = r"\bstd::time\b|\bSystemTime\b|\bInstant\b|\bLocal::now\b|\bUtc::now\b|\bnow\(\)";
    assert_eq!(offenders(clock), Vec::<String>::new());
}

#[test]
fn depends_on_chrono_without_its_clock() {
    // The `clock` feature is what provides `Local::now()`; without it core cannot read the time
    // even by accident (when built on its own).
    let manifest = fs::read_to_string(crate_dir().join("Cargo.toml")).unwrap();
    let chrono = manifest
        .lines()
        .find(|l| l.trim_start().starts_with("chrono"))
        .unwrap();
    assert!(chrono.contains("default-features = false"), "{chrono}");
    assert!(
        !chrono.contains("clock") && !chrono.contains("\"now\""),
        "{chrono}"
    );
}
