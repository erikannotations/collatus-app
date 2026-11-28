//! Golden tests against the original Python implementation.
//!
//! - difflib.json: `difflib.SequenceMatcher` opcodes and ratios for random
//!   sequences (autojunk on and off). The alignment model (ALIGNMENT.md)
//!   requires the Rust port to reproduce Python exactly.
//! - parse.json: file reading, as in the retired Python sidecar.

use collatus_lib::engine::{difflib::{SequenceMatcher, Tag}, parse};
use serde_json::Value;
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn read_json(p: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

#[test]
fn difflib_matches_python() {
    let cases = read_json(&fixtures().join("difflib.json"));
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 200);
    for (n, c) in cases.iter().enumerate() {
        let seq = |k: &str| c[k].as_array().unwrap().iter().map(|v| v.as_u64().unwrap() as u32).collect::<Vec<_>>();
        let (a, b) = (seq("a"), seq("b"));
        let sm = SequenceMatcher::new(&a, &b, c["autojunk"].as_bool().unwrap());
        let got: Vec<Value> = sm
            .get_opcodes()
            .into_iter()
            .map(|o| {
                let tag = match o.tag {
                    Tag::Equal => "equal",
                    Tag::Replace => "replace",
                    Tag::Delete => "delete",
                    Tag::Insert => "insert",
                };
                serde_json::json!([tag, o.i1, o.i2, o.j1, o.j2])
            })
            .collect();
        assert_eq!(Value::Array(got), c["opcodes"], "case {n}");
        // serde_json's default float parser may be off by one ULP, so allow
        // that much; the ratio formula itself is identical to Python's.
        let expected = c["ratio"].as_f64().unwrap();
        assert!((sm.ratio() - expected).abs() <= 2.0 * f64::EPSILON, "case {n} ratio {} vs {expected}", sm.ratio());
    }
}

#[test]
fn parse_matches_python() {
    let cases = read_json(&fixtures().join("parse.json"));
    for c in cases.as_array().unwrap() {
        let file = c["file"].as_str().unwrap();
        let path = fixtures().join("parse").join(file);
        let got = parse::parse_file(path.to_str().unwrap(), c["strip_tags"].as_bool().unwrap());
        // Tag-stripped XML deliberately departs from the Python engine, which
        // flattened everything into one paragraph and split words at inline
        // markup (`<hi>para</hi>graph` → "para graph") and kept the teiHeader.
        let improved = match file {
            "tei.xml" => Some("First paragraph, with tail.\n\nraw <cdata> & été\n\ncrlf line"),
            _ => None,
        };
        match (&got, c.get("ok")) {
            (Ok(r), Some(exp)) if r.format == "xml_stripped" && improved.is_some() => {
                assert_eq!(r.text, improved.unwrap(), "{file}");
                assert_eq!(serde_json::to_value(&r.filename).unwrap(), exp["filename"]);
            }
            (Ok(r), Some(exp)) => {
                assert_eq!(&serde_json::to_value(r).unwrap(), exp, "{file} strip={}", c["strip_tags"]);
            }
            (Err(e), None) => assert!(e.contains("Could not parse XML"), "{file}: {e}"),
            _ => panic!("{file} strip={}: got {got:?}, expected {c}", c["strip_tags"]),
        }
    }
}

#[test]
fn missing_file_reports_not_found() {
    let err = parse::parse_file("/definitely/not/here.txt", false).unwrap_err();
    assert!(err.contains("not found"), "{err}");
}

/// The Python and Rust engines consume the same witness pairs and expected
/// logical edits. A move appears once here, as it does in both CSV exports.
#[test]
fn shared_alignment_cases() {
    use collatus_lib::engine::collate::collate;
    let cases = read_json(&fixtures().join("alignment.json"));
    for case in cases.as_array().unwrap() {
        let alignment = collate(case["a"].as_str().unwrap(), case["b"].as_str().unwrap());
        let mut edits = vec![];
        for edit in &alignment.edits {
            let mut row = serde_json::to_value(edit).unwrap();
            if let Some(partner) = edit.partner {
                if edit.a.is_empty() {
                    continue;
                }
                row.as_object_mut().unwrap().remove("partner");
                row["b"] = Value::from(alignment.edits[partner as usize].b.clone());
            }
            edits.push(row);
        }
        assert_eq!(Value::Array(edits), case["edits"], "{}", case["name"]);
    }
}
