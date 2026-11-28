# Two-witness alignment model for Coleto and Collatus

**Alignment model 0.2 · 23 November 2026.** Collatus implements this model in Rust and Coleto implements it in Python.

## 1. Purpose

Coleto and Collatus both compare two versions of a text (*witnesses*) and answer the same question: **what changed, and what kind of change is it?** They present the answer differently:

- **Coleto** is an analysis pipeline for computational literary studies. Its outputs are a classified table of edits, statistics, and charts.
- **Collatus** is a desktop reading and editing tool. Its outputs are a side-by-side view, connector bars, and TEI, HTML and CSV exports.

This document defines the model both tools share. Given the same two texts and parameters, they should find the same edits and give them the same classification. Section 9 lists the things that may differ between them.

The model is rule-based and deterministic, with no machine learning, in keeping with Coleto's methodology.

## 2. Terms

| Term | Meaning |
|---|---|
| Witness A / B | The two versions being compared. Coleto calls them *version 1* and *version 2*. A is the reference for positions. |
| Token | A maximal run of non-whitespace characters. |
| Key | The comparison form of a token or sentence (§4). Alignment compares keys; output always shows the original text. |
| Sentence | A sequence of tokens produced by the sentence splitter (§3.2). A sentence never crosses a paragraph boundary. |
| Pair | An A-sentence group and a B-sentence group judged to be versions of each other (§5.2). |
| Edit | A maximal stretch where the aligned texts differ (§5.3). It is the unit that is reported, classified, coloured and exported. |
| Transposition | A deleted sentence and an inserted sentence elsewhere that are the same passage moved (§5.4). |

## 3. Segmentation

### 3.1 Input

- Decode as UTF-8 and translate line endings (`\r\n` and `\r`) to `\n`. Implementations may add their own encoding detection (Coleto) or format readers (Collatus's TEI/XML import). This model starts from the resulting plain text.
- **Whitespace** means exactly the characters for which Python's `str.isspace()` is true. That is Unicode White_Space plus U+001C–U+001F; Rust code must add the latter explicitly.

### 3.2 Paragraphs, sentences, tokens

1. **Paragraphs** are separated by one or more blank lines, meaning two or more consecutive `\n` characters (§3.1).
2. **Sentences.** Each paragraph is split into sentences. The splitter is implementation-defined (§9). It must be deterministic and must be applied identically to both witnesses. Alignment needs *consistent* boundaries, not linguistically perfect ones.
3. **Tokens.** Each sentence is split on whitespace into tokens.

A single `\n` inside a paragraph is ordinary whitespace for alignment. Collatus additionally records line breaks for display (§9).

## 4. Keys

**Token key:**
1. Apply Unicode NFC normalisation.
2. Strip leading and trailing characters in Unicode general category `P*` (all punctuation, including curly quotes and dashes).
3. Lowercase, using Unicode full case mapping as in Python `str.lower()` or Rust `str::to_lowercase()`.
4. If the result is empty, the key is the NFC-normalised token unchanged. This keeps punctuation-only tokens such as `—` or `* * *` distinct from each other.

**Sentence key:** the sequence of its token keys.

Two tokens with equal keys can still differ in their original text (for example `“Farewell!` and `"Farewell`). Such differences are found and classified in §5.3; they never stop the tokens from aligning.

## 5. Alignment

All matching uses a longest-matching-block algorithm (Ratcliff/Obershelp, i.e. Python's `difflib.SequenceMatcher`) with **autojunk off** and no junk function. Rust implementations must reproduce `SequenceMatcher` exactly, including which block wins a tie. Collatus already contains such a port with conformance tests.

### 5.1 Pass 1: sentence alignment

Align the A and B sentence sequences, comparing sentence keys. Matching blocks of sentences are **equal**. Every maximal non-equal stretch is a **block**, containing *m* A-sentences and *n* B-sentences (either may be 0).

Paragraph boundaries take **no part** in alignment. Because all paragraph boundaries look alike, they would act as false anchors, splitting one revised stretch into unrelated blocks; that is the sentence-level version of common words anchoring a word-level diff. Paragraph boundaries are carried with the sentence they precede, and are compared afterwards only where they sit before sentences that were aligned or paired with each other.

### 5.2 Pass 2: sentence pairing within blocks

Inside each block, choose an order-preserving set of **beads**, using dynamic programming as in classic sentence alignment (Gale and Church):

| Bead | Meaning | Gain |
|---|---|---|
| 1–1 | sentence revised | (*s* − τ) × *w* if *s* ≥ τ, otherwise not allowed |
| 2–1 / 1–2 | two sentences merged into one, or one split into two | (*s* − τ) × *w* if *s* ≥ τ, otherwise not allowed |
| 1–0 | sentence deleted | 0 |
| 0–1 | sentence inserted | 0 |

- *s* is the `SequenceMatcher` ratio of the two sides' token-key sequences, with the two sentences of a 2–1 or 1–2 bead concatenated: *s* = 2·*M*/*T*.
- *w* is the total number of tokens in the bead.
- τ is the pairing threshold (§7).

A 2–1 or 1–2 bead may only join two sentences from the **same paragraph**.

Choose the bead sequence with maximum total gain. **Tie-breaking**, which both tools must implement identically: fill the table row by row (A index outer, B index inner). At each cell, try beads in the order 1–1, 0–1, 1–0, 2–1, 1–2, and replace the current best only on a strictly greater gain. Trace back from (*m*, *n*). Trying 0–1 before 1–0 means unpaired deletions come before insertions in reading order.

This replaces positional pairing (zipping a block's sentences in order), which goes wrong as soon as a block contains a sentence that was added or removed before other revised sentences. Sentences that resemble nothing on the other side become whole-sentence deletions or insertions instead of being forced into a word-level comparison.

An implementation may restrict the table to a diagonal band for very large blocks. If it does, it must document the band width.

### 5.3 Pass 3: word alignment and edits

For each 1–1, 2–1 and 1–2 bead, align the two token sequences by token key. For sentences equal in Pass 1, the tokens are already aligned one-to-one.

An **edit** is a maximal run of aligned positions where the original token text differs. This includes:
- replaced, deleted and inserted tokens (non-equal stretches), and
- tokens whose keys are equal but whose original text differs (case, edge punctuation, quote style).

Adjacent differing positions belong to the same edit. Each whole-sentence deletion or insertion from Pass 2 is one edit. An edit's text on each side is its original tokens joined by single spaces (empty for insertions or deletions).

Within a paired sentence, `in to` → `into` and `end first` → `end-first` each form one edit. Unrelated sentences such as the two editions’ title-page credits can instead yield a deletion followed by an insertion.

### 5.4 Pass 4: transpositions

- **Candidates:** whole-sentence deletions and insertions from Pass 2 with at least 8 tokens.
- **Similarity:** Jaccard similarity of the two sentences' sets of token keys.
- **Matching:** for each candidate deletion, in A order, take the first unused insertion, in B order, with similarity ≥ θ (§7). Pair them, and use each insertion at most once.
- Matched pairs are reported as transpositions instead of a separate deletion and insertion.

## 6. Classification

Rules are tried **in order; the first that applies wins**. *a* and *b* are an edit's A and B text.

| # | Type | Category | Applies when |
|---|---|---|---|
| 1 | insertion | other | *a* is empty |
| 2 | deletion | other | *b* is empty |
| 3 | capitalization | script-identifiable | lowercase(*a*) = lowercase(*b*) |
| 4 | whitespace | script-identifiable | *a* = *b* after removing all whitespace |
| 5 | italics | script-identifiable | *a* = *b* after removing `*` and `_` |
| 6 | hyphenation | script-identifiable | *a* = *b* after removing whitespace and U+002D, U+2010, U+2011, U+2013 |
| 7 | punctuation | script-identifiable | *a* = *b* after removing all `P*` characters |
| 8 | numbers | script-identifiable | the digit runs differ and the texts are equal once the digit runs are removed; **or** both sides have ≤ 3 words and either side starts with a digit |
| 9 | combined | script-identifiable | *a* = *b* after rules 3–7 are applied together (lowercase, then remove whitespace, `*`, `_` and `P*`) |
| 10 | condensation | other | len(*a*) > len(*b*) + 3 |
| 11 | expansion | other | len(*b*) > len(*a*) + 3 |
| 12 | substitution | other | otherwise |

Transpositions get type **transposition**, category **other**.

Lengths are counted in Unicode code points. **Script-identifiable** edits are the ones Collatus calls *minor edits*, hidden by its "Show minor edits" toggle.

## 7. Parameters

| Parameter | Default | Notes |
|---|---|---|
| autojunk | off | at every level |
| τ, sentence pairing threshold | 0.4 | calibrated on the benchmark (§11.1) |
| transposition minimum length | 8 tokens | |
| θ, transposition threshold | 0.85 | Coleto `transposition_threshold` |
| condensation/expansion margin | 3 characters | |
| Levenshtein major/minor cutoff | 5 | Coleto only; an additional dimension, not a category |

Both tools should record the parameter values used. Coleto does this in `run-metadata.json`.

## 8. Conformance

A shared test suite, to be kept identical in both repositories, consists of:

1. **Unit cases.** Small text pairs with the expected edits as JSON (sides, text, type, category). The first set:

   | A | B | Expected |
   |---|---|---|
   | `he went in to the house` | `he went into the house` | one edit `in to`→`into`, whitespace |
   | `the end first point` | `the end-first point` | one edit, hyphenation |
   | `“Farewell!”` | `"Farewell"` | one edit, punctuation |
   | `“Farewell!”` | `"farewell"` | one edit, combined (case + punctuation) |
   | `Guys and Dolls` | `guys and dolls` | one edit `Guys`→`guys`, capitalization (Dolls→dolls is a second edit) |
   | `S1. S2. S3.` | `N. S1′. S2′. S3′.` (N new, S′ lightly revised) | N inserted; S1–S1′, S2–S2′, S3–S3′ paired, with **no** off-by-one |
   | `He went home, and slept.` | `He went home. He slept.` | 1–2 bead; edit `home, and`→`home. He` |
   | a sentence of ≥ 8 words moved two paragraphs later | | one transposition |
   | a sentence entirely rewritten (no shared content words) | | one deletion + one insertion, no word-level pairing |

2. **Benchmark.** *Frankenstein*, 1818 versus 1831 (Project Gutenberg #41445 and #42324, public domain), with the expected outcomes:
   - The 1831 Introduction is a single run of whole-sentence insertions.
   - Rewritten passages (Elizabeth's background in Vol. I ch. 1 / ch. 1; Justine's trial and execution) show as sentence-level deletions and insertions, not word-by-word pairings of unrelated text.
   - All script-identifiable differences in unchanged text are still found.

   The tools publish summary counts per type, which are compared across tools. Copyrighted benchmarks (e.g. *There Is No Antimemetics Division*) stay local.

## 9. What may differ between the tools

| | Coleto | Collatus |
|---|---|---|
| Language | Python | Rust |
| Sentence splitter | NLTK Punkt, language-specific | Unicode UAX #29 sentence boundaries, language-independent |
| Positions | v1-anchored item IDs (`42_3`, `42_ins1`) | the same item IDs in the CSV export; token positions internally |
| Line breaks / paragraphing | ignored | kept for display; differences in paragraphing shown as `¶` (structural, not classified as edits) |
| Output | classified CSV, statistics, charts, run metadata | full aligned text for display, connector bars per edit, TEI / HTML / CSV |

Because the sentence splitters differ, the two tools can disagree at sentence boundaries, for example after abbreviations, where Punkt usually does better. Conformance cases should therefore avoid ambiguous abbreviations. Agreement is required on everything downstream of segmentation.

## 10. Frankenstein benchmark

The complete 1818 and 1831 witnesses ship in Collatus’s `samples/` and Coleto’s `data/Frankenstein/input/`. Both repositories also carry an identical `alignment.json` test fixture with expected edit IDs, text, types and categories.

| Reported edit type | Collatus (Unicode) | Coleto (English Punkt) |
|---|---:|---:|
| Punctuation | 1,241 | 1,235 |
| Insertion | 521 | 521 |
| Deletion | 345 | 340 |
| Substitution | 326 | 325 |
| Expansion | 106 | 105 |
| Condensation | 85 | 86 |
| Hyphenation | 46 | 46 |
| Combined | 26 | 26 |
| Capitalization | 12 | 12 |
| Italics | 10 | 6 |
| Numbers | 2 | 2 |
| Whitespace | 2 | 2 |
| Transposition | 0 | 0 |
| **Total** | **2,722** | **2,706** |

The counts are from the default settings. Both tools identify the entire 1831 Introduction, through its signature and date, as consecutive insertions. For example, Collatus splits the initials in “M. W. S.” into three sentences and Coleto treats the signature as one. Supplying Collatus’s sentence and paragraph boundaries to Coleto reproduced all 2,722 edit rows, including their IDs, wording and classifications.

## 11. Open questions

1. **τ value.** *Calibrated 20 Nov 2026 on Frankenstein 1818/1831.* Among unpaired deletion/insertion sentence pairs within the same block, similarity counts were: 23 in [0.40, 0.50), 3 in [0.35, 0.40), 15 in [0.30, 0.35), 24 in [0.25, 0.30), 85 in [0.20, 0.25). Pairs at 0.40 or above were revisions of the same sentence (e.g. "Morning dawned before I arrived at the village of Chamounix…"); pairs below 0.35 were mostly thematically related rewrites, where a word-level comparison would mislead, or unrelated. τ = 0.4 sits at the gap. Re-check on other benchmarks.
2. **Transposition granularity.** Matching single sentences (as here, and as in Coleto) misses a moved *passage* whose individual sentences were also revised. Consider matching runs of consecutive deleted or inserted sentences.
3. **Single-word anchors within a pair.** Inside a paired sentence, a lone matching word between two changes (`the cat sat` → `a cat lay`) produces two edits. Should very short anchors be absorbed, making one edit? Current answer: no, since precision is preferred within similar sentences.
4. **NFC.** Applying NFC to keys hides differences between composed and decomposed accents. Should such a difference be reported as a script-identifiable *encoding* edit instead?
5. **Paragraphing in Coleto.** Should Coleto also report paragraph splits and merges, as a structural category?
