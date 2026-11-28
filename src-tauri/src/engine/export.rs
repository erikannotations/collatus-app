//! Export formatters. Each works at the level of *edits* (ALIGNMENT.md §5.3):
//!
//! - "tei"  → TEI P5 parallel segmentation: one <app> per edit, typed with
//!            its classification; paragraphs preserved
//! - "html" → self-contained side-by-side report
//! - "csv"  → apparatus: one row per edit (Coleto-style id, type, category)

use super::collate::{Alignment, EditKind, Status, Token};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ExportMeta {
    pub filename_a: Option<String>,
    pub filename_b: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExportOutput {
    pub content: String,
    pub filename: String,
}

pub fn export_result(format: &str, alignment: &Alignment, meta: &ExportMeta) -> Result<ExportOutput, String> {
    let date = chrono::Local::now().format("%Y-%m-%d").to_string();
    export_result_dated(format, alignment, meta, &date)
}

/// As [`export_result`], with the report date supplied (for tests).
pub fn export_result_dated(
    format: &str,
    alignment: &Alignment,
    meta: &ExportMeta,
    date: &str,
) -> Result<ExportOutput, String> {
    let name_a = meta.filename_a.as_deref().unwrap_or("Witness A");
    let name_b = meta.filename_b.as_deref().unwrap_or("Witness B");
    let (content, suffix) = match format {
        "tei" => (export_tei(alignment, name_a, name_b, date), "TEI.xml"),
        "html" => (export_html(alignment, name_a, name_b, date), "comparison.html"),
        "csv" => (export_csv(alignment, name_a, name_b), "differences.csv"),
        other => return Err(format!("Unknown export format: {other}")),
    };
    let filename = format!("{} - {suffix}", export_basename(meta));
    Ok(ExportOutput { content, filename })
}

/// Longest a witness name may be in a suggested filename (in characters).
const MAX_STEM_CHARS: usize = 40;

/// "<A> vs <B>" from the two input filenames, for the save dialog's default
/// name. Falls back to "Collation" if either name is missing.
fn export_basename(meta: &ExportMeta) -> String {
    let a = meta.filename_a.as_deref().map(filename_stem).unwrap_or_default();
    let b = meta.filename_b.as_deref().map(filename_stem).unwrap_or_default();
    if a.is_empty() || b.is_empty() {
        "Collation".into()
    } else {
        format!("{a} vs {b}")
    }
}

/// A filename without its extension, made safe for macOS and Windows and
/// shortened in the middle (editions often differ only at the end, e.g.
/// "…_1818" / "…_1831", so the end is kept).
fn filename_stem(name: &str) -> String {
    let stem = match name.rfind('.') {
        Some(i) if i > 0 => &name[..i],
        _ => name,
    };
    let safe: String = stem
        .chars()
        .map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join(" ");
    let safe = safe.trim_matches(|c: char| c == '.' || c == ' ');
    let chars: Vec<char> = safe.chars().collect();
    if chars.len() <= MAX_STEM_CHARS {
        return safe.to_string();
    }
    // Keep ~24 characters from the start and ~15 from the end, nudging each
    // cut by up to 6 characters to land on a word boundary rather than mid-word.
    let is_word = |c: char| c.is_alphanumeric();
    let n = chars.len();
    let mut head_end = 24;
    if let Some(k) = (18..=24).rev().find(|&k| !is_word(chars[k])) {
        head_end = k;
    }
    let mut tail_start = n - 15;
    if let Some(k) = (n - 21..=n - 15).rev().find(|&k| k > head_end && !is_word(chars[k - 1])) {
        tail_start = k;
    }
    let head: String = chars[..head_end].iter().collect();
    let tail: String = chars[tail_start..].iter().collect();
    format!("{}…{}", head.trim_end_matches([' ', '_', '-']), tail.trim_start_matches([' ', '_', '-']))
}

/// Python's `html.escape(s, quote=True)`.
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#x27;"),
            _ => out.push(c),
        }
    }
    out
}

fn a_text(t: &Token) -> Option<&str> {
    t.a.as_ref().map(|c| c.t.as_str())
}
fn b_text(t: &Token) -> Option<&str> {
    t.b.as_ref().map(|c| c.t.as_str())
}

/// Line-break tokens ("\n", "\n\n", …) as produced by the tokenizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Break {
    Line,
    Paragraph,
}

fn break_kind(s: &str) -> Option<Break> {
    if s.is_empty() || !s.chars().all(|c| c == '\n') {
        None
    } else if s.len() == 1 {
        Some(Break::Line)
    } else {
        Some(Break::Paragraph)
    }
}

/// TEI P5 parallel segmentation. Shared text is in <seg>; each edit is one
/// <app type="…" n="id"> with one <rdg> per witness. Paragraph breaks shared
/// by both witnesses become <p> boundaries, shared line breaks <lb/>; a break
/// in only one witness is recorded in that witness's <rdg> (<milestone
/// unit="paragraph"/> or <lb/>). The two halves of a transposition carry
/// xml:id and point at each other with @corresp.
fn export_tei(al: &Alignment, name_a: &str, name_b: &str, date: &str) -> String {
    let (ea, eb) = (esc(name_a), esc(name_b));
    let mut out = format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<TEI xmlns="http://www.tei-c.org/ns/1.0">
  <teiHeader>
    <fileDesc>
      <titleStmt>
        <title>Collation of {ea} and {eb}</title>
      </titleStmt>
      <publicationStmt>
        <p>Generated by Collatus on {date}.</p>
      </publicationStmt>
      <sourceDesc>
        <listWit>
          <witness xml:id="A">{ea}</witness>
          <witness xml:id="B">{eb}</witness>
        </listWit>
      </sourceDesc>
    </fileDesc>
    <encodingDesc>
      <variantEncoding method="parallel-segmentation" location="internal"/>
    </encodingDesc>
  </teiHeader>
  <text>
    <body>
"##
    );

    let mut in_p = false;
    let open_p = |out: &mut String, in_p: &mut bool| {
        if !*in_p {
            out.push_str("      <p>\n");
            *in_p = true;
        }
    };
    let close_p = |out: &mut String, in_p: &mut bool| {
        if *in_p {
            out.push_str("      </p>\n");
            *in_p = false;
        }
    };
    let break_el = |t: &str| match break_kind(t) {
        Some(Break::Paragraph) => r#"<milestone unit="paragraph"/>"#,
        _ => "<lb/>",
    };
    let rdg = |wit: &str, text: Option<&str>| match text {
        Some(t) if !t.is_empty() => format!(r##"<rdg wit="#{wit}">{t}</rdg>"##),
        _ => format!(r##"<rdg wit="#{wit}"/>"##),
    };
    // Break tokens have no edit ID. Those between two words of the same
    // edit belong in its readings. A break after its last word stays outside.
    let mut last_word = vec![0; al.edits.len()];
    for (i, t) in al.tokens.iter().enumerate() {
        if let Some(e) = t.e {
            last_word[e as usize] = i;
        }
    }
    let reading = |tokens: &[Token], side: fn(&Token) -> Option<&str>| {
        let mut xml = String::new();
        let mut after_word = false;
        for text in tokens.iter().filter_map(side) {
            if break_kind(text).is_some() {
                xml.push_str(break_el(text));
                after_word = false;
            } else {
                if after_word {
                    xml.push(' ');
                }
                xml.push_str(&esc(text));
                after_word = true;
            }
        }
        xml
    };

    let mut i = 0;
    while i < al.tokens.len() {
        let start = i;
        let t = &al.tokens[i];
        i += 1;
        let (a, b) = (a_text(t), b_text(t));
        let (ka, kb) = (a.and_then(break_kind), b.and_then(break_kind));
        if ka.is_some() || kb.is_some() {
            if ka.is_some() && ka == kb {
                if ka == Some(Break::Paragraph) {
                    close_p(&mut out, &mut in_p);
                } else {
                    open_p(&mut out, &mut in_p);
                    out.push_str("        <lb/>\n");
                }
            } else {
                open_p(&mut out, &mut in_p);
                let line = format!("<app>{}{}</app>", rdg("A", a.map(break_el)), rdg("B", b.map(break_el)));
                out.push_str(&format!("        {line}\n"));
            }
            continue;
        }
        open_p(&mut out, &mut in_p);
        let line = match t.e {
            None => format!("<seg>{}</seg>", esc(a.or(b).unwrap_or(""))),
            Some(e) => {
                i = last_word[e as usize] + 1;
                let tokens = &al.tokens[start..i];
                let edit = &al.edits[e as usize];
                let link = match edit.partner {
                    Some(p) => format!(r##" xml:id="e{e}" corresp="#e{p}""##),
                    None => String::new(),
                };
                format!(
                    r#"<app type="{}" n="{}"{link}>{}{}</app>"#,
                    edit.kind.as_str(),
                    esc(&edit.id),
                    rdg("A", Some(&reading(tokens, a_text))),
                    rdg("B", Some(&reading(tokens, b_text)))
                )
            }
        };
        out.push_str("        ");
        out.push_str(&line);
        out.push('\n');
    }
    close_p(&mut out, &mut in_p);
    out.push_str("    </body>\n  </text>\n</TEI>\n");
    out
}

fn export_html(al: &Alignment, name_a: &str, name_b: &str, date: &str) -> String {
    let render = |side_a: bool| -> String {
        let mut parts = Vec::new();
        for t in &al.tokens {
            let Some(text) = (if side_a { a_text(t) } else { b_text(t) }) else { continue };
            // Line breaks are shown as breaks (as in the app), never highlighted.
            if break_kind(text).is_some() {
                parts.push("<br>".repeat(text.len()));
                continue;
            }
            let Some(e) = t.e else {
                parts.push(esc(text));
                continue;
            };
            let edit = &al.edits[e as usize];
            let cls = match (edit.kind, t.status, side_a) {
                (EditKind::Transposition, _, _) => "moved",
                (_, Status::Variant, _) => "variant",
                (_, _, true) => "del",
                (_, _, false) => "add",
            };
            parts.push(format!(r#"<mark class="{cls}" title="{}">{}</mark>"#, edit.kind.as_str(), esc(text)));
        }
        parts.join(" ")
    };
    let (ea, eb) = (esc(name_a), esc(name_b));
    let (ra, rb) = (render(true), render(false));
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="UTF-8">
<title>Collation Report — {ea} / {eb}</title>
<style>
  body {{ font-family: Georgia, serif; max-width: 1200px; margin: 2em auto; padding: 0 1em; }}
  h1 {{ font-size: 1.2em; color: #333; }}
  .panes {{ display: grid; grid-template-columns: 1fr 1fr; gap: 2em; }}
  .pane h2 {{ font-size: 1em; color: #666; border-bottom: 1px solid #ddd; padding-bottom: .4em; }}
  .pane p {{ line-height: 1.8; }}
  mark.variant {{ background: #ffe066; }}
  mark.add {{ background: #b8f5b8; }}
  mark.del {{ background: #ffc0c0; }}
  mark.moved {{ background: #e3d4f5; }}
  footer {{ margin-top: 2em; font-size: .75em; color: #999; }}
</style>
</head>
<body>
<h1>Collation Report</h1>
<div class="panes">
  <div class="pane"><h2>{ea}</h2><p>{ra}</p></div>
  <div class="pane"><h2>{eb}</h2><p>{rb}</p></div>
</div>
<footer>Generated by Collatus on {date}</footer>
</body>
</html>"#
    )
}

/// One CSV field, quoted the way Python's `csv.writer` (QUOTE_MINIMAL) does.
fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\r', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

fn csv_row(out: &mut String, fields: &[&str]) {
    let row: Vec<String> = fields.iter().map(|f| csv_field(f)).collect();
    out.push_str(&row.join(","));
    out.push_str("\r\n");
}

/// One row per edit, in reading order. A transposition is one row: the
/// passage as it stood in A, as it stands in B, and where it moved to.
fn export_csv(al: &Alignment, name_a: &str, name_b: &str) -> String {
    let mut out = String::new();
    csv_row(&mut out, &["id", "type", "category", name_a, name_b, "moved to"]);
    for edit in &al.edits {
        let (b, moved_to) = match (edit.kind, edit.partner) {
            (EditKind::Transposition, Some(_)) if edit.a.is_empty() => continue, // B half
            (EditKind::Transposition, Some(p)) => {
                let other = &al.edits[p as usize];
                (other.b.as_str(), other.id.as_str())
            }
            _ => (edit.b.as_str(), ""),
        };
        csv_row(&mut out, &[&edit.id, edit.kind.as_str(), edit.category.as_str(), &edit.a, b, moved_to]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(a: Option<&str>, b: Option<&str>, format: &str) -> String {
        let meta = ExportMeta { filename_a: a.map(Into::into), filename_b: b.map(Into::into) };
        let empty = Alignment { tokens: vec![], edits: vec![] };
        export_result_dated(format, &empty, &meta, "2000-01-01").unwrap().filename
    }

    #[test]
    fn filenames_include_both_witnesses() {
        let (a, b) = (Some("Frankenstein_1818.txt"), Some("Frankenstein_1831.xml"));
        assert_eq!(name(a, b, "tei"), "Frankenstein_1818 vs Frankenstein_1831 - TEI.xml");
        assert_eq!(name(a, b, "html"), "Frankenstein_1818 vs Frankenstein_1831 - comparison.html");
        assert_eq!(name(a, b, "csv"), "Frankenstein_1818 vs Frankenstein_1831 - differences.csv");
    }

    #[test]
    fn long_names_are_shortened_in_the_middle() {
        let n = name(
            Some("There Is No Antimemetics Division_pro.txt"),
            Some("There Is No Antimemetics Division_self_pub.txt"),
            "csv",
        );
        assert_eq!(
            n,
            "There Is No Antimemetics Division_pro vs There Is No Antimemetics…Division_self_pub - differences.csv"
        );
        // No word boundary nearby: plain cut.
        let long = "x".repeat(60);
        assert_eq!(filename_stem(&format!("{long}.txt")).chars().count(), 24 + 1 + 15);
    }

    #[test]
    fn unsafe_characters_and_missing_names() {
        assert_eq!(name(Some("a:b/c?.txt"), Some(".hidden"), "tei"), "a_b_c_ vs hidden - TEI.xml");
        assert_eq!(name(None, Some("b.txt"), "html"), "Collation - comparison.html");
        assert_eq!(name(Some(""), Some("b.txt"), "csv"), "Collation - differences.csv");
    }

    fn export(format: &str, a: &str, b: &str) -> String {
        let al = crate::engine::collate::collate(a, b);
        let meta = ExportMeta { filename_a: Some("A.txt".into()), filename_b: Some("B.txt".into()) };
        export_result_dated(format, &al, &meta, "2000-01-01").unwrap().content
    }

    #[test]
    fn tei_is_complete_and_keeps_paragraphs() {
        let tei = export("tei", "One two.\n\nThree four.\nFive.", "One too.\n\nThree four.\nFive.\n\nSix.");
        let doc = roxmltree::Document::parse(&tei).expect("well-formed");
        let tag = |n: &str| doc.descendants().filter(|e| e.has_tag_name(n)).count();
        for required in ["titleStmt", "publicationStmt", "sourceDesc", "listWit", "variantEncoding"] {
            assert_eq!(tag(required), 1, "missing {required}");
        }
        let ids: Vec<_> = doc
            .descendants()
            .filter(|e| e.has_tag_name("witness"))
            .filter_map(|e| e.attribute(("http://www.w3.org/XML/1998/namespace", "id")))
            .collect();
        assert_eq!(ids, vec!["A", "B"]);
        // Shared paragraph break -> two body <p>; shared line break -> <lb/>;
        // the paragraph only in B -> a milestone in B's reading.
        assert_eq!(tag("p"), 1 + 2, "publicationStmt/p plus two body paragraphs:\n{tei}");
        assert_eq!(tag("lb"), 1);
        assert_eq!(tag("milestone"), 1);
        assert!(tei.contains(r##"<app type="substitution" n="1_1"><rdg wit="#A">two.</rdg><rdg wit="#B">too.</rdg></app>"##), "{tei}");
        assert!(tei.contains(r##"<app type="insertion" n="3_ins1"><rdg wit="#A"/><rdg wit="#B">Six.</rdg></app>"##), "{tei}");
    }

    #[test]
    fn tei_preserves_break_positions_in_each_reading() {
        let tei = export("tei", "It felt cold\nand damp outside today.", "It felt warm &\ndry outside today.");
        roxmltree::Document::parse(&tei).expect("well-formed");
        assert!(tei.contains(r##"<rdg wit="#A">cold<lb/>and damp</rdg><rdg wit="#B">warm &amp;<lb/>dry</rdg>"##), "{tei}");
        assert_eq!(tei.matches("<lb/>").count(), 2);
    }

    #[test]
    fn tei_links_transposition_halves() {
        let moved = "The ancient mariner stopped one of three wedding guests at the gate.";
        let a = format!("Alpha one.\n\n{moved}\n\nBeta two.\n\nGamma three.");
        let b = format!("Alpha one.\n\nBeta two.\n\nGamma three.\n\n{moved}");
        let tei = export("tei", &a, &b);
        roxmltree::Document::parse(&tei).expect("well-formed");
        assert!(tei.contains(r##"type="transposition" n="2_1" xml:id="e0" corresp="#e1""##), "{tei}");
        assert!(tei.contains(r##"xml:id="e1" corresp="#e0""##), "{tei}");
        let csv = export("csv", &a, &b);
        assert_eq!(csv.lines().count(), 2, "{csv}");
        assert!(csv.contains("2_1,transposition,other,"), "{csv}");
        assert!(csv.trim_end().ends_with(",4_ins1"), "{csv}");
    }

    #[test]
    fn html_keeps_paragraph_breaks() {
        let html = export("html", "One.\n\nTwo.", "One.\n\nTwo!");
        assert_eq!(html.matches("<br><br>").count(), 2, "{html}");
        assert!(html.contains(r#"<mark class="variant" title="punctuation">Two.</mark>"#), "{html}");
    }

    #[test]
    fn csv_one_row_per_edit() {
        let csv = export("csv", "he went in to the house, and Slept.", "he went into the house and slept.");
        let rows: Vec<&str> = csv.lines().collect();
        assert_eq!(rows[0], "id,type,category,A.txt,B.txt,moved to");
        assert_eq!(rows[1], "1_1,whitespace,script-identifiable,in to,into,");
        assert_eq!(rows[2], "1_2,punctuation,script-identifiable,\"house,\",house,");
        assert_eq!(rows[3], "1_3,capitalization,script-identifiable,Slept.,slept.,");
        assert_eq!(rows.len(), 4);
    }
}
