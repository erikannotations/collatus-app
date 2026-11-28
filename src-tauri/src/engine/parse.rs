//! File ingestion (port of the original `sidecar/parse.py`).
//!
//! - Plain text (anything not `.xml`): decoded as UTF-8 (invalid bytes become
//!   U+FFFD) with universal-newline translation, like Python's `read_text()`.
//! - XML/TEI with `strip_tags`: every text node in document order, each
//!   trimmed, non-empty ones joined with single spaces. Comments and
//!   processing instructions are skipped. External entities and DTDs are never
//!   fetched.
//! - XML without `strip_tags`: the raw markup, read as plain text.

use super::collate::py_isspace;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParsedFile {
    pub text: String,
    pub filename: String,
    pub format: String,
}

pub fn parse_file(path: &str, strip_tags: bool) -> Result<ParsedFile, String> {
    let p = Path::new(path);
    let filename = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let bytes = std::fs::read(p).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => format!("File not found: {path}"),
        _ => format!("Could not read {filename}: {e}"),
    })?;

    let is_xml = p.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case("xml")).unwrap_or(false);
    if is_xml && strip_tags {
        let text = xml_text(&bytes)?;
        return Ok(ParsedFile { text, filename, format: "xml_stripped".into() });
    }
    Ok(ParsedFile { text: decode_text(&bytes), filename, format: "text".into() })
}

/// UTF-8 (lossy) with `\r\n` and lone `\r` translated to `\n`.
pub fn decode_text(bytes: &[u8]) -> String {
    let s = String::from_utf8_lossy(bytes);
    if !s.contains('\r') {
        return s.into_owned();
    }
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Decode XML bytes honouring a BOM or the `encoding` in the XML declaration.
fn decode_xml(bytes: &[u8]) -> String {
    if let Some((enc, bom_len)) = encoding_rs::Encoding::for_bom(bytes) {
        return enc.decode_without_bom_handling(&bytes[bom_len..]).0.into_owned();
    }
    let head = &bytes[..bytes.len().min(256)];
    let declared = std::str::from_utf8(head)
        .ok()
        .or_else(|| std::str::from_utf8(&head[..head.iter().position(|&b| b >= 0x80).unwrap_or(head.len())]).ok())
        .and_then(|h| {
            let decl = h.strip_prefix("<?xml")?;
            let decl = &decl[..decl.find("?>")?];
            let rest = &decl[decl.find("encoding")? + "encoding".len()..];
            let rest = rest.trim_start().strip_prefix('=')?.trim_start();
            let quote = rest.chars().next().filter(|c| *c == '"' || *c == '\'')?;
            let rest = &rest[1..];
            Some(rest[..rest.find(quote)?].to_string())
        });
    let enc = declared
        .and_then(|label| encoding_rs::Encoding::for_label(label.as_bytes()))
        .unwrap_or(encoding_rs::UTF_8);
    enc.decode_without_bom_handling(bytes).0.into_owned()
}

/// Elements that start a new paragraph (rendered as a blank line).
const BLOCK: &[&str] = &[
    "p", "div", "div1", "div2", "div3", "div4", "div5", "div6", "div7", "head", "ab", "lg", "l", "list",
    "item", "table", "row", "sp", "speaker", "stage", "front", "body", "back", "titlePage", "docTitle",
    "titlePart", "byline", "docAuthor", "docImprint", "epigraph", "opener", "closer", "salute", "signed",
    "dateline", "trailer", "argument", "castList", "castItem", "figure", "floatingText",
];

/// Inline elements that can sit inside a word (`<hi>para</hi>graph`), so
/// their boundaries are not word breaks. Any element not listed here or in
/// BLOCK separates words, as in the original engine.
const INLINE: &[&str] = &[
    "hi", "emph", "foreign", "term", "name", "persName", "placeName", "orgName", "geogName", "rs", "add",
    "del", "unclear", "supplied", "seg", "w", "c", "g", "num", "date", "time", "title", "q", "quote", "said",
    "mentioned", "soCalled", "ref", "measure", "damage", "surplus", "gloss", "distinct", "ex", "am", "pb",
    "cb", "milestone", "anchor",
];

/// Accumulates text, collapsing whitespace runs and deferring separators so
/// there are never leading/trailing spaces or breaks.
#[derive(Default)]
struct TextBuilder {
    out: String,
    pending_space: bool,
    /// 0 = none, 1 = line break, 2 = paragraph break
    pending_break: u8,
}

impl TextBuilder {
    fn space(&mut self) {
        self.pending_space = true;
    }
    fn brk(&mut self, level: u8) {
        self.pending_break = self.pending_break.max(level);
    }
    fn text(&mut self, t: &str) {
        for c in t.chars() {
            if py_isspace(c) {
                self.pending_space = true;
                continue;
            }
            if !self.out.is_empty() {
                match self.pending_break {
                    0 if self.pending_space => self.out.push(' '),
                    0 => {}
                    n => (0..n).for_each(|_| self.out.push('\n')),
                }
            }
            self.pending_space = false;
            self.pending_break = 0;
            self.out.push(c);
        }
    }
}

fn walk(node: roxmltree::Node, b: &mut TextBuilder) {
    for child in node.children() {
        if child.is_text() {
            b.text(child.text().unwrap_or(""));
            continue;
        }
        if !child.is_element() {
            continue; // comments, processing instructions
        }
        let name = child.tag_name().name();
        match name {
            "teiHeader" => {}
            "lb" if child.attribute("break") == Some("no") => {}
            "lb" => b.brk(1),
            _ if BLOCK.contains(&name) => {
                b.brk(2);
                walk(child, b);
                b.brk(2);
            }
            _ if INLINE.contains(&name) => walk(child, b),
            _ => {
                b.space();
                walk(child, b);
                b.space();
            }
        }
    }
}

/// Text content of an XML document: TEI header omitted, block elements
/// separated by blank lines, `<lb/>` as a line break, inline markup joined
/// without breaking words, other whitespace collapsed to single spaces.
fn xml_text(bytes: &[u8]) -> Result<String, String> {
    let source = decode_xml(bytes);
    // roxmltree rejects an XML declaration naming a non-UTF-8 encoding once
    // the text is already decoded, so drop the declaration before parsing.
    let body = match source.strip_prefix("<?xml") {
        Some(rest) => rest.find("?>").map(|i| &rest[i + 2..]).unwrap_or(&source),
        None => &source,
    };
    let opts = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let doc = roxmltree::Document::parse_with_options(body, opts).map_err(|e| format!("Could not parse XML: {e}"))?;
    let mut b = TextBuilder::default();
    walk(doc.root(), &mut b);
    Ok(b.out)
}

#[cfg(test)]
mod tests {
    use super::xml_text;

    fn t(xml: &str) -> String {
        xml_text(xml.as_bytes()).unwrap()
    }

    #[test]
    fn paragraphs_and_line_breaks() {
        let xml = r#"<TEI xmlns="http://www.tei-c.org/ns/1.0"><teiHeader><title>Meta</title></teiHeader>
            <text><body>
              <head>Chapter  One</head>
              <p>First line<lb/>second
                 line</p>
              <p>Next <hi rend="i">para</hi>graph, <persName>Marion</persName>’s.</p>
              <lg><l>verse one</l><l>verse two</l></lg>
            </body></text></TEI>"#;
        assert_eq!(
            t(xml),
            "Chapter One\n\nFirst line\nsecond line\n\nNext paragraph, Marion’s.\n\nverse one\n\nverse two"
        );
    }

    #[test]
    fn unknown_elements_separate_words() {
        assert_eq!(t("<r>  a  <b> b </b>c<x>d</x></r>"), "a b c d");
        assert_eq!(t("<r><a>one</a><b>two</b></r>"), "one two");
    }

    #[test]
    fn non_breaking_lb_and_comments() {
        assert_eq!(t(r#"<p>colo<lb break="no"/>ur<!-- c --> red<?pi x?></p>"#), "colour red");
    }
}
