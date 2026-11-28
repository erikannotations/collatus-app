//! Two-witness collation following the alignment model shared with Coleto
//! (see ALIGNMENT.md at the repository root; section numbers below refer to it).
//!
//! 1. Segment each witness into paragraphs, sentences and tokens (§3).
//! 2. Align sentences by key (§5.1); paragraph breaks are carried along
//!    with the sentence they precede and take no part in alignment.
//! 3. Within non-equal stretches, pair sentences by similarity — 1–1, 2–1,
//!    1–2, or unpaired (§5.2).
//! 4. Align tokens within each pair; every maximal run of differing tokens is
//!    one *edit* (§5.3), classified by the shared rules (§6).
//! 5. Whole-sentence deletions and insertions that are the same passage are
//!    reported as transpositions (§5.4).
//!
//! The output keeps every token of both witnesses, in order, for display:
//! `tokens` (each optionally tagged with its edit) plus the list of `edits`.

use super::difflib::{SequenceMatcher, Tag};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use unicode_general_category::{get_general_category, GeneralCategory as GC};
use unicode_normalization::UnicodeNormalization;
use unicode_segmentation::UnicodeSegmentation;

/// τ: minimum similarity for two sentences (or a sentence and a pair of
/// sentences) to be compared word by word (§5.2, §7). Calibrated on
/// Frankenstein 1818/1831; see ALIGNMENT.md §11.
pub const PAIRING_THRESHOLD: f64 = 0.4;
/// Whole-sentence deletions/insertions shorter than this are never
/// considered transpositions (§5.4).
pub const TRANSPOSITION_MIN_TOKENS: usize = 8;
/// θ: minimum Jaccard similarity for a transposition (§5.4).
pub const TRANSPOSITION_THRESHOLD: f64 = 0.85;
/// Condensation/expansion margin in characters (§6).
const LENGTH_MARGIN: usize = 3;

// ── Output schema ───────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cell {
    pub t: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Match,
    Variant,
    Add,
    Del,
}

/// One displayed token. Word tokens that belong to an edit carry its index
/// in `e`; line/paragraph breaks never belong to an edit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Token {
    pub a: Option<Cell>,
    pub b: Option<Cell>,
    pub status: Status,
    #[serde(default)]
    pub minor: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum EditKind {
    Insertion,
    Deletion,
    Capitalization,
    Whitespace,
    Italics,
    Hyphenation,
    Punctuation,
    Numbers,
    Combined,
    Condensation,
    Expansion,
    Substitution,
    Transposition,
}

impl EditKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EditKind::Insertion => "insertion",
            EditKind::Deletion => "deletion",
            EditKind::Capitalization => "capitalization",
            EditKind::Whitespace => "whitespace",
            EditKind::Italics => "italics",
            EditKind::Hyphenation => "hyphenation",
            EditKind::Punctuation => "punctuation",
            EditKind::Numbers => "numbers",
            EditKind::Combined => "combined",
            EditKind::Condensation => "condensation",
            EditKind::Expansion => "expansion",
            EditKind::Substitution => "substitution",
            EditKind::Transposition => "transposition",
        }
    }

    pub fn category(self) -> Category {
        use EditKind::*;
        match self {
            Capitalization | Whitespace | Italics | Hyphenation | Punctuation | Numbers | Combined => {
                Category::ScriptIdentifiable
            }
            _ => Category::Other,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Category {
    ScriptIdentifiable,
    Other,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::ScriptIdentifiable => "script-identifiable",
            Category::Other => "other",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Edit {
    /// Coleto-style position id, anchored on witness A's sentences:
    /// "42_3" (third edit in A-sentence 42) or "42_ins1" (first whole
    /// sentence inserted after A-sentence 42).
    pub id: String,
    #[serde(rename = "type")]
    pub kind: EditKind,
    pub category: Category,
    /// A's text (tokens joined by single spaces); empty for insertions.
    pub a: String,
    /// B's text; empty for deletions.
    pub b: String,
    /// For a transposition: the index of the other half of the pair.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub partner: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Alignment {
    pub tokens: Vec<Token>,
    #[serde(default)]
    pub edits: Vec<Edit>,
}

// ── Characters and keys (§3.1, §4) ──────────────────────────────────────

/// Python's `str.isspace()`: Unicode White_Space plus U+001C–U+001F.
pub fn py_isspace(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

fn is_punct(c: char) -> bool {
    matches!(
        get_general_category(c),
        GC::ConnectorPunctuation
            | GC::DashPunctuation
            | GC::OpenPunctuation
            | GC::ClosePunctuation
            | GC::InitialPunctuation
            | GC::FinalPunctuation
            | GC::OtherPunctuation
    )
}

fn is_digit(c: char) -> bool {
    get_general_category(c) == GC::DecimalNumber
}

/// Python `re.findall(r'\n+|\S+', text)`, with byte offsets.
fn tokenize_with_offsets(text: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut iter = text.char_indices().peekable();
    while let Some((start, c)) = iter.next() {
        if c == '\n' {
            let mut end = start + 1;
            while let Some(&(i, '\n')) = iter.peek() {
                end = i + 1;
                iter.next();
            }
            out.push((start, &text[start..end]));
        } else if !py_isspace(c) {
            let mut end = start + c.len_utf8();
            while let Some(&(i, nc)) = iter.peek() {
                if py_isspace(nc) {
                    break;
                }
                end = i + nc.len_utf8();
                iter.next();
            }
            out.push((start, &text[start..end]));
        }
    }
    out
}

/// Words and newline runs, in order (`\n+|\S+`).
pub fn tokenize(text: &str) -> Vec<&str> {
    tokenize_with_offsets(text).into_iter().map(|(_, t)| t).collect()
}

/// Token key (§4): NFC, edge punctuation stripped, lowercased; a token that
/// is all punctuation keys as itself (NFC).
pub fn token_key(token: &str) -> String {
    let nfc: String = token.nfc().collect();
    let key = nfc.trim_matches(is_punct).to_lowercase();
    if key.is_empty() {
        nfc
    } else {
        key
    }
}

#[derive(Default)]
struct Interner(HashMap<String, u32>);

impl Interner {
    fn id(&mut self, s: String) -> u32 {
        let next = self.0.len() as u32;
        *self.0.entry(s).or_insert(next)
    }
}

// ── Segmentation (§3.2) ─────────────────────────────────────────────────

struct Word<'t> {
    text: &'t str,
    key: u32,
    /// A single line break directly after this word (display only).
    brk: Option<&'t str>,
    sent: usize,
}

/// Paragraph breaks are not aligned (they would act as false anchors, like
/// common words at word level); each sentence carries the breaks before it.
struct Sent<'t> {
    words: Range<usize>,
    /// Paragraph breaks (two or more newlines, or a stray leading newline)
    /// between the previous sentence and this one.
    paras_before: Vec<&'t str>,
}

#[derive(Default)]
struct Witness<'t> {
    words: Vec<Word<'t>>,
    sents: Vec<Sent<'t>>,
    /// Paragraph breaks after the last sentence.
    trailing: Vec<&'t str>,
}

impl<'t> Witness<'t> {
    fn segment(text: &'t str, keys: &mut Interner) -> Self {
        let mut w = Witness::default();
        let mut para: Vec<(usize, &'t str)> = Vec::new();
        for (off, tok) in tokenize_with_offsets(text) {
            if tok.len() >= 2 && tok.starts_with('\n') {
                w.push_paragraph(text, &para, keys);
                para.clear();
                w.trailing.push(tok);
            } else {
                para.push((off, tok));
            }
        }
        w.push_paragraph(text, &para, keys);
        w
    }

    fn push_paragraph(&mut self, text: &'t str, toks: &[(usize, &'t str)], keys: &mut Interner) {
        let Some(first_word) = toks.iter().position(|(_, t)| !t.starts_with('\n')) else {
            // Only line breaks (e.g. a leading "\n"): keep for display.
            self.trailing.extend(toks.iter().map(|&(_, t)| t));
            return;
        };
        self.trailing.extend(toks[..first_word].iter().map(|&(_, t)| t));

        // Sentence boundaries (UAX #29). Single newlines inside a paragraph
        // are ordinary whitespace here (otherwise UAX #29 would end a sentence
        // at every hard-wrapped line); replacing them keeps byte offsets.
        let start = toks[first_word].0;
        let (last_off, last_tok) = toks[toks.len() - 1];
        let end = last_off + last_tok.len();
        let flat = text[start..end].replace('\n', " ");
        let bounds: Vec<usize> = flat.split_sentence_bound_indices().map(|(i, _)| i).collect();

        let mut current: Option<usize> = None; // local sentence number
        for &(off, tok) in &toks[first_word..] {
            if tok.starts_with('\n') {
                if let Some(prev) = self.words.last_mut() {
                    prev.brk = Some(tok);
                }
                continue;
            }
            let local = bounds.partition_point(|&b| b <= off - start).saturating_sub(1);
            if current != Some(local) {
                current = Some(local);
                let at = self.words.len();
                self.sents.push(Sent { words: at..at, paras_before: std::mem::take(&mut self.trailing) });
            }
            let sent = self.sents.len() - 1;
            self.words.push(Word { text: tok, key: keys.id(token_key(tok)), brk: None, sent });
            self.sents[sent].words.end = self.words.len();
        }
    }

    fn sent_keys(&self, s: usize) -> impl Iterator<Item = u32> + '_ {
        self.words[self.sents[s].words.clone()].iter().map(|w| w.key)
    }
}

// ── Classification (§6) ─────────────────────────────────────────────────

fn without(s: &str, drop: impl Fn(char) -> bool) -> String {
    s.chars().filter(|&c| !drop(c)).collect()
}

fn digit_runs(s: &str) -> HashSet<String> {
    let mut runs = HashSet::new();
    let mut cur = String::new();
    for c in s.chars() {
        if is_digit(c) {
            cur.push(c);
        } else if !cur.is_empty() {
            runs.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        runs.insert(cur);
    }
    runs
}

/// Classify an edit by the ordered rules of §6 (first match wins).
pub fn classify(a: &str, b: &str) -> EditKind {
    use EditKind::*;
    if a.is_empty() {
        return Insertion;
    }
    if b.is_empty() {
        return Deletion;
    }
    let (la, lb) = (a.to_lowercase(), b.to_lowercase());
    if la == lb {
        return Capitalization;
    }
    if without(a, py_isspace) == without(b, py_isspace) {
        return Whitespace;
    }
    let italic = |c: char| c == '*' || c == '_';
    if without(a, italic) == without(b, italic) {
        return Italics;
    }
    let hyphen = |c: char| py_isspace(c) || matches!(c, '-' | '\u{2010}' | '\u{2011}' | '\u{2013}');
    if without(a, hyphen) == without(b, hyphen) {
        return Hyphenation;
    }
    if without(a, is_punct) == without(b, is_punct) {
        return Punctuation;
    }
    let strip_digits = |s: &str| without(s, is_digit).trim_matches(py_isspace).to_string();
    let words = |s: &str| s.split(py_isspace).filter(|w| !w.is_empty()).count();
    let starts_digit = |s: &str| s.chars().next().is_some_and(is_digit);
    if (digit_runs(a) != digit_runs(b) && strip_digits(a) == strip_digits(b))
        || (words(a).max(words(b)) <= 3 && (starts_digit(a) || starts_digit(b)))
    {
        return Numbers;
    }
    let all = |c: char| py_isspace(c) || c == '*' || c == '_' || is_punct(c);
    if without(&la, all) == without(&lb, all) {
        return Combined;
    }
    let (ca, cb) = (a.chars().count(), b.chars().count());
    if ca > cb + LENGTH_MARGIN {
        Condensation
    } else if cb > ca + LENGTH_MARGIN {
        Expansion
    } else {
        Substitution
    }
}

// ── Sentence pairing (§5.2) ─────────────────────────────────────────────

/// Similarity of two token-key sequences, or None if it is certainly below
/// τ (cheap upper bounds are checked first; the result is exact otherwise).
fn similarity(a: &[u32], b: &[u32]) -> Option<f64> {
    let total = (a.len() + b.len()) as f64;
    if total == 0.0 || 2.0 * a.len().min(b.len()) as f64 / total < PAIRING_THRESHOLD {
        return None;
    }
    // Multiset intersection bound (difflib's quick_ratio).
    let (mut sa, mut sb) = (a.to_vec(), b.to_vec());
    sa.sort_unstable();
    sb.sort_unstable();
    let (mut i, mut j, mut common) = (0, 0, 0usize);
    while i < sa.len() && j < sb.len() {
        match sa[i].cmp(&sb[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                common += 1;
                i += 1;
                j += 1;
            }
        }
    }
    if 2.0 * common as f64 / total < PAIRING_THRESHOLD {
        return None;
    }
    let s = SequenceMatcher::new(a, b, false).ratio();
    (s >= PAIRING_THRESHOLD).then_some(s)
}

/// Beads as (A sentences consumed, B sentences consumed).
type Bead = (usize, usize);

/// Order-preserving sentence pairing maximising Σ (s − τ)·w (§5.2).
/// `join_a[k]` / `join_b[k]`: sentence k and k+1 of the block are in the same
/// paragraph (so may form a 2–1 or 1–2 bead).
fn pair_sentences(wa: &Witness, sa: &[usize], join_a: &[bool], wb: &Witness, sb: &[usize], join_b: &[bool]) -> Vec<Bead> {
    let (m, n) = (sa.len(), sb.len());
    if m == 0 || n == 0 {
        return vec![(usize::from(m > 0), usize::from(n > 0)); m.max(n)];
    }
    let ka: Vec<Vec<u32>> = sa.iter().map(|&s| wa.sent_keys(s).collect()).collect();
    let kb: Vec<Vec<u32>> = sb.iter().map(|&s| wb.sent_keys(s).collect()).collect();
    let concat = |v: &[Vec<u32>]| -> Vec<u32> { v.concat() };

    let cols = n + 1;
    let mut best = vec![f64::NEG_INFINITY; (m + 1) * cols];
    let mut back: Vec<Bead> = vec![(0, 0); (m + 1) * cols];
    best[0] = 0.0;
    for i in 0..=m {
        for j in 0..=n {
            if i == 0 && j == 0 {
                continue;
            }
            let mut cur = f64::NEG_INFINITY;
            let mut choice = (0, 0);
            let mut consider = |gain: f64, bead: Bead| {
                if gain > cur {
                    cur = gain;
                    choice = bead;
                }
            };
            let pairing = |da: usize, db: usize| -> Option<f64> {
                let a = concat(&ka[i - da..i]);
                let b = concat(&kb[j - db..j]);
                similarity(&a, &b).map(|s| (s - PAIRING_THRESHOLD) * (a.len() + b.len()) as f64)
            };
            // Order matters for ties: 1–1, 0–1, 1–0, 2–1, 1–2. (Preferring 0–1
            // at a cell puts unpaired deletions before insertions after traceback.)
            if i >= 1 && j >= 1 {
                if let Some(g) = pairing(1, 1) {
                    consider(best[(i - 1) * cols + j - 1] + g, (1, 1));
                }
            }
            if j >= 1 {
                consider(best[i * cols + j - 1], (0, 1));
            }
            if i >= 1 {
                consider(best[(i - 1) * cols + j], (1, 0));
            }
            if i >= 2 && j >= 1 && join_a[i - 2] {
                if let Some(g) = pairing(2, 1) {
                    consider(best[(i - 2) * cols + j - 1] + g, (2, 1));
                }
            }
            if i >= 1 && j >= 2 && join_b[j - 2] {
                if let Some(g) = pairing(1, 2) {
                    consider(best[(i - 1) * cols + j - 2] + g, (1, 2));
                }
            }
            best[i * cols + j] = cur;
            back[i * cols + j] = choice;
        }
    }
    let (mut i, mut j) = (m, n);
    let mut beads = Vec::new();
    while i > 0 || j > 0 {
        let bead = back[i * cols + j];
        beads.push(bead);
        i -= bead.0;
        j -= bead.1;
    }
    beads.reverse();
    beads
}

// ── Building the output (§5.3) ──────────────────────────────────────────

#[derive(Clone, Copy)]
enum Pos {
    Pair(usize, usize),
    A(usize),
    B(usize),
}

/// Which kind of stretch a run of positions comes from (for edit ids).
#[derive(Clone, Copy, PartialEq)]
enum Origin {
    Words,
    WholeDeletion,
    WholeInsertion,
}

struct Builder<'w, 't> {
    a: &'w Witness<'t>,
    b: &'w Witness<'t>,
    tokens: Vec<Token>,
    edits: Vec<Edit>,
    /// Per edit: whole-sentence origin and token keys (for transpositions).
    whole: Vec<Option<(Origin, Vec<u32>)>>,
    word_counter: HashMap<usize, u32>,
    ins_counter: HashMap<usize, u32>,
    /// Number of A sentences emitted so far.
    a_done: usize,
}

fn cell(t: &str) -> Option<Cell> {
    Some(Cell { t: t.to_string() })
}

impl<'w, 't> Builder<'w, 't> {
    fn push(&mut self, a: Option<&str>, b: Option<&str>, status: Status, minor: bool, e: Option<u32>) {
        self.tokens.push(Token { a: a.and_then(cell), b: b.and_then(cell), status, minor, e });
    }

    /// A break shared by both witnesses is a match; one present in only one
    /// is shown on that side (structure, never an edit).
    fn push_break(&mut self, a: Option<&str>, b: Option<&str>) {
        match (a, b) {
            (Some(_), Some(_)) => self.push(a, b, Status::Match, false, None),
            (Some(_), None) => self.push(a, None, Status::Del, false, None),
            (None, Some(_)) => self.push(None, b, Status::Add, false, None),
            (None, None) => {}
        }
    }

    fn next_id(&mut self, origin: Origin, first_a_sent: Option<usize>, default_sent: usize) -> String {
        if origin == Origin::WholeInsertion {
            let boundary = self.a_done.max(1);
            let n = self.ins_counter.entry(boundary).or_insert(0);
            *n += 1;
            return format!("{boundary}_ins{n}");
        }
        let pos = first_a_sent.unwrap_or(default_sent) + 1;
        let n = self.word_counter.entry(pos).or_insert(0);
        *n += 1;
        format!("{pos}_{n}")
    }

    /// Emit aligned positions: identical pairs as matches, every maximal run
    /// of differing positions as one edit.
    fn emit(&mut self, positions: &[Pos], origin: Origin, default_sent: usize) {
        let (wa, wb) = (self.a, self.b);
        let identical = |p: &Pos| matches!(*p, Pos::Pair(i, j) if wa.words[i].text == wb.words[j].text);
        let mut k = 0;
        while k < positions.len() {
            if identical(&positions[k]) {
                let Pos::Pair(i, j) = positions[k] else { unreachable!() };
                self.push(Some(wa.words[i].text), Some(wb.words[j].text), Status::Match, false, None);
                self.push_break(wa.words[i].brk, wb.words[j].brk);
                k += 1;
                continue;
            }
            let start = k;
            while k < positions.len() && !identical(&positions[k]) {
                k += 1;
            }
            let run = &positions[start..k];
            let a_idx: Vec<usize> = run.iter().filter_map(|p| match *p { Pos::Pair(i, _) | Pos::A(i) => Some(i), _ => None }).collect();
            let b_idx: Vec<usize> = run.iter().filter_map(|p| match *p { Pos::Pair(_, j) | Pos::B(j) => Some(j), _ => None }).collect();
            let join = |w: &Witness, idx: &[usize]| idx.iter().map(|&i| w.words[i].text).collect::<Vec<_>>().join(" ");
            let (ta, tb) = (join(wa, &a_idx), join(wb, &b_idx));
            let kind = classify(&ta, &tb);
            let id = self.next_id(origin, a_idx.first().map(|&i| wa.words[i].sent), default_sent);
            let e = self.edits.len() as u32;
            self.edits.push(Edit { id, kind, category: kind.category(), a: ta, b: tb, partner: None });
            self.whole.push(match origin {
                Origin::WholeDeletion => Some((origin, a_idx.iter().map(|&i| wa.words[i].key).collect())),
                Origin::WholeInsertion => Some((origin, b_idx.iter().map(|&j| wb.words[j].key).collect())),
                Origin::Words => None,
            });
            let status = match (a_idx.is_empty(), b_idx.is_empty()) {
                (false, false) => Status::Variant,
                (false, true) => Status::Del,
                _ => Status::Add,
            };
            let minor = kind.category() == Category::ScriptIdentifiable;
            for p in run {
                match *p {
                    Pos::Pair(i, j) => {
                        self.push(Some(wa.words[i].text), Some(wb.words[j].text), status, minor, Some(e));
                        self.push_break(wa.words[i].brk, wb.words[j].brk);
                    }
                    Pos::A(i) => {
                        self.push(Some(wa.words[i].text), None, status, minor, Some(e));
                        self.push_break(wa.words[i].brk, None);
                    }
                    Pos::B(j) => {
                        self.push(None, Some(wb.words[j].text), status, minor, Some(e));
                        self.push_break(None, wb.words[j].brk);
                    }
                }
            }
        }
    }

    /// Word-level alignment of a sentence bead (§5.3).
    fn emit_bead(&mut self, a_sents: &[usize], b_sents: &[usize]) {
        let (wa, wb) = (self.a, self.b);
        let a_words: Vec<usize> = a_sents.iter().flat_map(|&s| wa.sents[s].words.clone()).collect();
        let b_words: Vec<usize> = b_sents.iter().flat_map(|&s| wb.sents[s].words.clone()).collect();
        let default_sent = a_sents.first().copied().unwrap_or(0);
        if b_words.is_empty() {
            let pos: Vec<Pos> = a_words.iter().map(|&i| Pos::A(i)).collect();
            self.emit(&pos, Origin::WholeDeletion, default_sent);
        } else if a_words.is_empty() {
            let pos: Vec<Pos> = b_words.iter().map(|&j| Pos::B(j)).collect();
            self.emit(&pos, Origin::WholeInsertion, default_sent);
        } else {
            let ka: Vec<u32> = a_words.iter().map(|&i| wa.words[i].key).collect();
            let kb: Vec<u32> = b_words.iter().map(|&j| wb.words[j].key).collect();
            let mut pos = Vec::with_capacity(a_words.len().max(b_words.len()));
            for op in SequenceMatcher::new(&ka, &kb, false).get_opcodes() {
                if op.tag == Tag::Equal {
                    pos.extend((op.i1..op.i2).zip(op.j1..op.j2).map(|(i, j)| Pos::Pair(a_words[i], b_words[j])));
                } else {
                    pos.extend((op.i1..op.i2).map(|i| Pos::A(a_words[i])));
                    pos.extend((op.j1..op.j2).map(|j| Pos::B(b_words[j])));
                }
            }
            self.emit(&pos, Origin::Words, default_sent);
        }
        self.a_done += a_sents.len();
    }

    /// A non-equal stretch of sentences (§5.2).
    fn emit_block(&mut self, sa: Range<usize>, sb: Range<usize>) {
        let (wa, wb) = (self.a, self.b);
        let (sa, sb): (Vec<usize>, Vec<usize>) = (sa.collect(), sb.collect());
        // Sentence k may join k+1 in a 2–1 / 1–2 bead only within a paragraph.
        let join = |w: &Witness, s: &[usize]| -> Vec<bool> {
            s.iter().map(|&k| w.sents.get(k + 1).is_some_and(|n| n.paras_before.is_empty())).collect()
        };
        let beads = pair_sentences(wa, &sa, &join(wa, &sa), wb, &sb, &join(wb, &sb));
        let (mut na, mut nb) = (0, 0);
        for (da, db) in beads {
            let pa: &[&str] = if da > 0 { &wa.sents[sa[na]].paras_before } else { &[] };
            let pb: &[&str] = if db > 0 { &wb.sents[sb[nb]].paras_before } else { &[] };
            self.emit_paras(pa, pb);
            self.emit_bead(&sa[na..na + da], &sb[nb..nb + db]);
            na += da;
            nb += db;
        }
    }

    /// Paragraph breaks before a sentence (or at the end): shared where both
    /// witnesses have one, otherwise shown on the side that has it.
    fn emit_paras(&mut self, pa: &[&str], pb: &[&str]) {
        for k in 0..pa.len().max(pb.len()) {
            self.push_break(pa.get(k).copied(), pb.get(k).copied());
        }
    }

    /// §5.4: pair whole-sentence deletions with insertions of the same passage.
    fn detect_transpositions(&mut self) {
        let key_set = |keys: &[u32]| keys.iter().copied().collect::<HashSet<u32>>();
        let candidates = |origin: Origin| -> Vec<(usize, HashSet<u32>)> {
            self.whole
                .iter()
                .enumerate()
                .filter_map(|(e, w)| match w {
                    Some((o, keys)) if *o == origin && keys.len() >= TRANSPOSITION_MIN_TOKENS => Some((e, key_set(keys))),
                    _ => None,
                })
                .collect()
        };
        let dels = candidates(Origin::WholeDeletion);
        let inss = candidates(Origin::WholeInsertion);
        let mut used = vec![false; inss.len()];
        let mut pairs = Vec::new();
        for (d, dset) in &dels {
            for (k, (i, iset)) in inss.iter().enumerate() {
                if used[k] {
                    continue;
                }
                let inter = dset.intersection(iset).count() as f64;
                let union = dset.union(iset).count() as f64;
                if inter / union >= TRANSPOSITION_THRESHOLD {
                    used[k] = true;
                    pairs.push((*d, *i));
                    break;
                }
            }
        }
        for (d, i) in pairs {
            for (e, partner) in [(d, i), (i, d)] {
                let edit = &mut self.edits[e];
                edit.kind = EditKind::Transposition;
                edit.category = Category::Other;
                edit.partner = Some(partner as u32);
            }
        }
    }
}

/// Collate two witnesses (A, B) per ALIGNMENT.md.
pub fn collate(text_a: &str, text_b: &str) -> Alignment {
    let mut keys = Interner::default();
    let wa = Witness::segment(text_a, &mut keys);
    let wb = Witness::segment(text_b, &mut keys);

    // Pass 1 (§5.1): align sentences by key. Paragraph breaks take no part.
    let mut sent_ids: HashMap<Vec<u32>, u32> = HashMap::new();
    let mut ids = |w: &Witness| -> Vec<u32> {
        (0..w.sents.len())
            .map(|s| {
                let next = sent_ids.len() as u32;
                *sent_ids.entry(w.sent_keys(s).collect()).or_insert(next)
            })
            .collect()
    };
    let (ia, ib) = (ids(&wa), ids(&wb));

    let mut out = Builder {
        a: &wa,
        b: &wb,
        tokens: Vec::with_capacity(wa.words.len().max(wb.words.len()) * 11 / 10),
        edits: Vec::new(),
        whole: Vec::new(),
        word_counter: HashMap::new(),
        ins_counter: HashMap::new(),
        a_done: 0,
    };
    for op in SequenceMatcher::new(&ia, &ib, false).get_opcodes() {
        if op.tag != Tag::Equal {
            out.emit_block(op.i1..op.i2, op.j1..op.j2);
            continue;
        }
        for (s, t) in (op.i1..op.i2).zip(op.j1..op.j2) {
            out.emit_paras(&wa.sents[s].paras_before, &wb.sents[t].paras_before);
            // Equal keys: tokens correspond one to one.
            let pos: Vec<Pos> = wa.sents[s].words.clone().zip(wb.sents[t].words.clone()).map(|(i, j)| Pos::Pair(i, j)).collect();
            out.emit(&pos, Origin::Words, s);
            out.a_done += 1;
        }
    }
    out.emit_paras(&wa.trailing, &wb.trailing);
    out.detect_transpositions();
    let edits = out.edits;
    let mut tokens = out.tokens;
    // Transposition halves are not "minor" and keep their del/add status.
    for t in tokens.iter_mut() {
        if let Some(e) = t.e {
            t.minor = edits[e as usize].category == Category::ScriptIdentifiable;
        }
    }
    Alignment { tokens, edits }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edits(a: &str, b: &str) -> Vec<(String, String, EditKind)> {
        collate(a, b).edits.into_iter().map(|e| (e.a, e.b, e.kind)).collect()
    }

    fn e(a: &str, b: &str, k: EditKind) -> (String, String, EditKind) {
        (a.into(), b.into(), k)
    }

    #[test]
    fn tokenize_matches_python_regex() {
        assert_eq!(tokenize("a  b\n\nc\t d\u{1c}e\n"), vec!["a", "b", "\n\n", "c", "d", "e", "\n"]);
        assert!(tokenize("").is_empty());
    }

    #[test]
    fn whitespace_set_matches_python() {
        let expected: Vec<u32> = vec![
            0x9, 0xa, 0xb, 0xc, 0xd, 0x1c, 0x1d, 0x1e, 0x1f, 0x20, 0x85, 0xa0, 0x1680, 0x2000, 0x2001, 0x2002,
            0x2003, 0x2004, 0x2005, 0x2006, 0x2007, 0x2008, 0x2009, 0x200a, 0x2028, 0x2029, 0x202f, 0x205f, 0x3000,
        ];
        let actual: Vec<u32> =
            (0..=0x10FFFFu32).filter_map(char::from_u32).filter(|&c| py_isspace(c)).map(u32::from).collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn keys() {
        assert_eq!(token_key("“Farewell!”"), "farewell");
        assert_eq!(token_key("\"Farewell"), "farewell");
        assert_eq!(token_key("—"), "—");
        assert_eq!(token_key("e\u{301}"), "é"); // NFC
    }

    // ── ALIGNMENT.md §8 conformance cases ──

    #[test]
    fn spec_whitespace_merge() {
        assert_eq!(
            edits("he went in to the house", "he went into the house"),
            vec![e("in to", "into", EditKind::Whitespace)]
        );
    }

    #[test]
    fn spec_hyphenation() {
        assert_eq!(
            edits("the end first point", "the end-first point"),
            vec![e("end first", "end-first", EditKind::Hyphenation)]
        );
    }

    #[test]
    fn spec_punctuation_and_combined() {
        assert_eq!(edits("“Farewell!”", "\"Farewell\""), vec![e("“Farewell!”", "\"Farewell\"", EditKind::Punctuation)]);
        assert_eq!(edits("“Farewell!”", "\"farewell\""), vec![e("“Farewell!”", "\"farewell\"", EditKind::Combined)]);
    }

    #[test]
    fn spec_capitalization_two_edits() {
        assert_eq!(
            edits("Guys and Dolls", "guys and dolls"),
            vec![e("Guys", "guys", EditKind::Capitalization), e("Dolls", "dolls", EditKind::Capitalization)]
        );
    }

    #[test]
    fn spec_inserted_sentence_no_off_by_one() {
        let a = "The ship sailed north in the spring. The crew was cheerful and strong. Walton wrote to his sister often.";
        let b = "Everything had changed. The ship sailed north in the early spring. The crew was cheerful and very strong. \
                 Walton wrote to his dear sister often.";
        let got = edits(a, b);
        assert_eq!(
            got,
            vec![
                e("", "Everything had changed.", EditKind::Insertion),
                e("", "early", EditKind::Insertion),
                e("", "very", EditKind::Insertion),
                e("", "dear", EditKind::Insertion),
            ]
        );
        let ids: Vec<String> = collate(a, b).edits.into_iter().map(|e| e.id).collect();
        assert_eq!(ids, vec!["1_ins1", "1_1", "2_1", "3_1"]);
    }

    #[test]
    fn spec_sentence_split_is_one_to_two_bead() {
        assert_eq!(
            edits("He went home, and slept soundly that night.", "He went home. He slept soundly that night."),
            vec![e("home, and", "home. He", EditKind::Substitution)]
        );
    }

    #[test]
    fn spec_rewritten_sentence_is_delete_plus_insert() {
        let got = edits(
            "Same start here. My father had a sister whom he tenderly loved. Same end here.",
            "Same start here. Much as they were attached to each other, they seemed inexhaustible. Same end here.",
        );
        assert_eq!(
            got,
            vec![
                e("My father had a sister whom he tenderly loved.", "", EditKind::Deletion),
                e("", "Much as they were attached to each other, they seemed inexhaustible.", EditKind::Insertion),
            ]
        );
    }

    #[test]
    fn spec_transposition() {
        let moved = "The ancient mariner stopped one of three wedding guests at the gate.";
        let a = format!("First paragraph here.\n\n{moved}\n\nSecond paragraph here.\n\nThird paragraph here.");
        let b = "First paragraph here.\n\nSecond paragraph here.\n\nThird paragraph here.\n\n".to_string() + moved;
        let al = collate(&a, &b);
        let t: Vec<_> = al.edits.iter().filter(|e| e.kind == EditKind::Transposition).collect();
        assert_eq!(t.len(), 2, "{:?}", al.edits);
        assert_eq!(t[0].partner, Some(1));
        assert_eq!(t[1].partner, Some(0));
    }

    #[test]
    fn classification_rules() {
        use EditKind::*;
        assert_eq!(classify("in to", "into"), Whitespace);
        assert_eq!(classify("*word*", "_word_"), Italics);
        assert_eq!(classify("to day", "to-day"), Hyphenation);
        assert_eq!(classify("day;", "day:"), Punctuation);
        assert_eq!(classify("chapter 12", "chapter 13"), Numbers);
        assert_eq!(classify("12", "twelve"), Numbers);
        assert_eq!(classify("Day,", "day"), Combined);
        assert_eq!(classify("a great many", "many"), Condensation);
        assert_eq!(classify("many", "a great many"), Expansion);
        assert_eq!(classify("cat", "dog"), Substitution);
    }

    #[test]
    fn both_witnesses_preserved_in_order() {
        let (a, b) = ("One two.\n\nThree four five.\nSix.", "One too.\n\nThree five.\n\n\nSix seven.");
        let al = collate(a, b);
        let side = |f: fn(&Token) -> &Option<Cell>| al.tokens.iter().filter_map(|t| f(t).as_ref()).map(|c| c.t.as_str()).collect::<Vec<_>>();
        assert_eq!(side(|t| &t.a), tokenize(a));
        assert_eq!(side(|t| &t.b), tokenize(b));
    }

    #[test]
    fn empty_inputs() {
        assert!(collate("", "").tokens.is_empty());
        assert_eq!(edits("", "Hello there."), vec![e("", "Hello there.", EditKind::Insertion)]);
    }
}
