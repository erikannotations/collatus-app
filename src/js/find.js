/**
 * find.js — ⌘F / Ctrl+F find bar for the collated view.
 *
 * Hidden until invoked. Searches both panes at once (case-insensitive; curly
 * and straight quotes treated alike; phrases may span line breaks), steps
 * through matches in reading order, and scrolls the current match to the
 * middle of its pane — the other pane follows via sync.js.
 *
 * A phrase found at the same place in both texts counts as one match.
 * Matches are marked with outlines/box-shadows only, which never change
 * layout, so the connector-bar positions cached by connectors.js stay valid.
 */

const BAR   = document.getElementById('find-bar');
const INPUT = document.getElementById('find-input');
const COUNT = document.getElementById('find-count');
const CONTENT = { a: document.getElementById('content-a'), b: document.getElementById('content-b') };

const MAX_MARKED = 2000; // outline at most this many matches (all remain steppable)

let index = null;   // { a: PaneIndex, b: PaneIndex }, built lazily per render
let hits = [];      // [{ lo, hi, primary: 'a'|'b', spans: [el, ...], anchor: el }]
let current = -1;
let lastQuery = null; // query the current `hits` were computed for
let debounce = null;

export function initFind() {
  document.addEventListener('keydown', e => {
    const mod = e.metaKey || e.ctrlKey;
    const key = e.key.toLowerCase();
    if (mod && key === 'f') {
      e.preventDefault();
      open();
    } else if (mod && key === 'g' && isOpen()) {
      e.preventDefault();
      step(e.shiftKey ? -1 : 1);
    }
  });

  INPUT.addEventListener('keydown', e => {
    if (e.key === 'Enter') {
      e.preventDefault();
      clearTimeout(debounce);
      if (INPUT.value !== lastQuery) search();
      else step(e.shiftKey ? -1 : 1);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      close();
    }
  });

  INPUT.addEventListener('input', () => {
    clearTimeout(debounce);
    debounce = setTimeout(search, 150);
  });

  document.getElementById('find-prev').addEventListener('click', () => step(-1));
  document.getElementById('find-next').addEventListener('click', () => step(1));
  document.getElementById('find-close').addEventListener('click', close);
  window.addEventListener('resize', () => { if (isOpen()) place(); });
}

/** Call whenever the panes are re-rendered or cleared. */
export function resetFind() {
  clearMarks();
  index = null;
  hits = [];
  current = -1;
  lastQuery = null;
  if (isOpen()) search();
}

function isOpen() { return !BAR.classList.contains('hidden'); }

/** Sit just below the "Variant A / Variant B" header row, at the right. */
function place() {
  const row = document.getElementById('variant-header-row');
  BAR.style.top = `${Math.round(row.getBoundingClientRect().bottom) + 8}px`;
}

function open() {
  place();
  BAR.classList.remove('hidden');
  INPUT.focus();
  INPUT.select();
}

function close() {
  BAR.classList.add('hidden');
  clearMarks();
  hits = [];
  current = -1;
  lastQuery = null;
  COUNT.textContent = '';
}

// ── Indexing ────────────────────────────────────────────────────────────

/** Lower-case and fold typographic quotes so “Are and "Are both match. */
function norm(s) {
  return s.toLowerCase().replace(/[‘’‚‛′`]/g, "'").replace(/[“”„‟″]/g, '"');
}

/**
 * One pane's searchable text: each token span's normalized text joined by
 * single spaces (line breaks count as spaces), plus each span's start offset.
 */
function buildPane(side) {
  const spans = Array.from(CONTENT[side].querySelectorAll('span[data-slot]'));
  const starts = new Array(spans.length);
  const parts = new Array(spans.length);
  let len = 0;
  for (let i = 0; i < spans.length; i++) {
    starts[i] = len;
    parts[i] = norm(spans[i].textContent);
    len += parts[i].length + 1;
  }
  return { spans, starts, text: parts.join(' ') };
}

/** Index of the last span starting at or before `offset`. */
function spanAt(pane, offset) {
  let lo = 0, hi = pane.starts.length - 1;
  while (lo < hi) {
    const mid = (lo + hi + 1) >> 1;
    if (pane.starts[mid] <= offset) lo = mid; else hi = mid - 1;
  }
  return lo;
}

function findInPane(pane, side, q) {
  const out = [];
  for (let at = pane.text.indexOf(q); at !== -1; at = pane.text.indexOf(q, at + 1)) {
    const first = spanAt(pane, at);
    const last = spanAt(pane, at + q.length - 1);
    const spans = pane.spans.slice(first, last + 1);
    out.push({ side, spans, lo: +spans[0].dataset.slot, hi: +spans[spans.length - 1].dataset.slot });
  }
  return out;
}

// ── Searching ───────────────────────────────────────────────────────────

function search() {
  lastQuery = INPUT.value;
  clearMarks();
  hits = [];
  current = -1;

  const q = norm(INPUT.value).trim().replace(/\s+/g, ' ');
  if (q.length < 2) { COUNT.textContent = ''; return; }

  if (!index) {
    if (!CONTENT.a.querySelector('span[data-slot]')) {
      COUNT.textContent = 'Load two texts first';
      return;
    }
    index = { a: buildPane('a'), b: buildPane('b') };
  }

  const inA = findInPane(index.a, 'a', q);
  const inB = findInPane(index.b, 'b', q);

  // Merge a B match into the A match covering the same aligned tokens.
  const merged = new Set();
  hits = inA.map(h => ({ lo: h.lo, hi: h.hi, primary: 'a', spans: h.spans, anchor: h.spans[0] }));
  for (const hb of inB) {
    const i = lastHitStartingBy(inA, hb.hi);
    if (i >= 0 && inA[i].hi >= hb.lo && !merged.has(i)) {
      merged.add(i);
      hits[i].spans = hits[i].spans.concat(hb.spans);
    } else {
      hits.push({ lo: hb.lo, hi: hb.hi, primary: 'b', spans: hb.spans, anchor: hb.spans[0] });
    }
  }
  hits.sort((x, y) => x.lo - y.lo || (x.primary === 'a' ? -1 : 1));

  hits.slice(0, MAX_MARKED).forEach(h => h.spans.forEach(s => s.classList.add('find-hit')));

  if (hits.length === 0) {
    COUNT.textContent = 'No matches';
    return;
  }
  // Start from the first match at or below what's currently on screen.
  const viewTop = CONTENT.a.scrollTop;
  const startAt = hits.findIndex(h => absTop(h.anchor, CONTENT[h.primary]) >= viewTop);
  go(startAt === -1 ? 0 : startAt);
}

function lastHitStartingBy(list, slot) {
  let lo = 0, hi = list.length - 1, ans = -1;
  while (lo <= hi) {
    const mid = (lo + hi) >> 1;
    if (list[mid].lo <= slot) { ans = mid; lo = mid + 1; } else hi = mid - 1;
  }
  return ans;
}

function step(dir) {
  if (lastQuery !== INPUT.value) { search(); return; }
  if (hits.length === 0) return;
  go((current + dir + hits.length) % hits.length);
}

function go(i) {
  if (current >= 0 && hits[current]) hits[current].spans.forEach(s => s.classList.remove('find-current'));
  current = i;
  const h = hits[i];
  h.spans.forEach(s => s.classList.add('find-hit', 'find-current'));
  COUNT.textContent = `${i + 1} of ${hits.length}`;

  const pane = CONTENT[h.primary];
  pane.scrollTop = absTop(h.anchor, pane) - pane.clientHeight / 2;
}

function absTop(el, pane) {
  return el.getBoundingClientRect().top - pane.getBoundingClientRect().top + pane.scrollTop;
}

function clearMarks() {
  document.querySelectorAll('.find-hit').forEach(s => s.classList.remove('find-hit', 'find-current'));
}
