/**
 * connectors.js — draws per-variant connector lines inside the gutter column.
 *
 * For each variant token pair a line runs from the gutter's left edge (at the
 * A-token's vertical centre) to its right edge (at the B-token's vertical
 * centre). Lines are clipped by the gutter's own overflow:hidden.
 *
 * One bar per edit (ALIGNMENT.md §5.3), not per word; moved passages get a
 * purple bar from their old to their new position.
 *
 * Performance: buildBarCache() measures each edit and the viewport geometry
 * once. The cache is ordered by document position, so drawBars() can
 * binary-search the small range that intersects the viewport without layout
 * reads or a full scan on every scroll frame.
 *
 * Four shades of blue encode edit weight:
 *   minor  ≤ 8 combined chars  → #c8dff5  (lightest)
 *   minor  > 8 combined chars  → #90bceb
 *   major  ≤ 30 combined chars → #4a90d9
 *   major  > 30 combined chars → #1e5fa8  (darkest)
 */

const GUTTER   = document.getElementById('gutter');
const CONTENT_A = document.getElementById('content-a');
const CONTENT_B = document.getElementById('content-b');
const SVG_NS   = 'http://www.w3.org/2000/svg';

const STROKE_W = 5;
const MOVED_STROKE = '#9b59b6';

const SVG = document.createElementNS(SVG_NS, 'svg');
SVG.style.cssText = 'position:absolute;top:0;left:0;width:100%;height:100%;pointer-events:none;overflow:hidden;';
SVG.setAttribute('overflow', 'hidden');
GUTTER.appendChild(SVG);

// One bar per edit that has text on both sides, from its first A word to its
// first B word, plus one per moved passage (A half → B half).
// Each entry: { absYA, absYB, isMinor, chars, moved }
// absY = element centre y relative to the top of its scroll container
// (scroll-position-independent, only changes on reflow/resize).
// connectorPairs is in document order on both sides (binary-searchable);
// movedPairs are few and can run in any direction, so they're scanned.
let connectorPairs = [];
let movedPairs = [];
let viewport = { aTop: 0, bTop: 0, width: 0, height: 0 };
let barsVisible = true;

export function buildBarCache() {
  const cARect = CONTENT_A.getBoundingClientRect();
  const cBRect = CONTENT_B.getBoundingClientRect();
  const gutterRect = GUTTER.getBoundingClientRect();

  viewport = {
    aTop: cARect.top - gutterRect.top,
    bTop: cBRect.top - gutterRect.top,
    width: gutterRect.width,
    height: gutterRect.height,
  };

  // First span of each edit on each side, and each edit's total length.
  const collect = (content) => {
    const first = new Map();
    const chars = new Map();
    content.querySelectorAll('span[data-edit]').forEach(el => {
      const e = el.dataset.edit;
      chars.set(e, (chars.get(e) || 0) + el.textContent.length);
      if (!first.has(e)) first.set(e, el);
    });
    return { first, chars };
  };
  const A = collect(CONTENT_A);
  const B = collect(CONTENT_B);

  const centre = (el, rect, content) => {
    const rects = el.getClientRects();
    if (rects.length === 0) return null;
    const r = rects[0]; // first line box — avoids mid-gap for wrapped spans
    return r.top + r.height / 2 - rect.top + content.scrollTop;
  };

  connectorPairs = [];
  movedPairs = [];
  for (const [e, elA] of A.first) {
    const moved = elA.classList.contains('tok-moved');
    const target = moved ? elA.dataset.partner : e;
    const elB = B.first.get(target);
    if (!elB) continue;
    const absYA = centre(elA, cARect, CONTENT_A);
    const absYB = centre(elB, cBRect, CONTENT_B);
    if (absYA === null || absYB === null) continue;
    const pair = {
      absYA,
      absYB,
      isMinor: elA.classList.contains('minor-edit'),
      chars: (A.chars.get(e) || 0) + (B.chars.get(target) || 0),
      moved,
    };
    (moved ? movedPairs : connectorPairs).push(pair);
  }
}

export function drawBars() {
  if (!barsVisible) return;
  if (connectorPairs.length === 0 && movedPairs.length === 0) { SVG.replaceChildren(); return; }

  const hideMinor  = CONTENT_A.classList.contains('hide-minor');
  const w          = viewport.width;
  const h          = viewport.height;
  const aOffset    = viewport.aTop - CONTENT_A.scrollTop;
  const bOffset    = viewport.bTop - CONTENT_B.scrollTop;
  const start      = lowerBound(pair =>
    Math.max(pair.absYA + aOffset, pair.absYB + bOffset) >= 0
  );
  const end        = lowerBound(pair =>
    Math.min(pair.absYA + aOffset, pair.absYB + bOffset) > h
  );

  const frag = document.createDocumentFragment();
  const draw = ({ absYA, absYB, isMinor, chars, moved }) => {
    const y1 = absYA + aOffset;
    const y2 = absYB + bOffset;
    // Extend endpoints past gutter edges along the line's own slope so the
    // line still passes through (0,y1) and (w,y2) after SVG clips it flush.
    const ext = STROKE_W * (y2 - y1) / w;
    const line = document.createElementNS(SVG_NS, 'line');
    line.setAttribute('x1', -STROKE_W);
    line.setAttribute('y1', y1 - ext);
    line.setAttribute('x2', w + STROKE_W);
    line.setAttribute('y2', y2 + ext);
    line.setAttribute('stroke', moved ? MOVED_STROKE : _stroke(isMinor, chars));
    line.setAttribute('stroke-width', STROKE_W);
    line.setAttribute('opacity', '0.85');
    frag.appendChild(line);
  };

  for (let i = start; i < end; i++) {
    const pair = connectorPairs[i];
    if (hideMinor && pair.isMinor) continue;
    draw(pair);
  }
  for (const pair of movedPairs) {
    const y1 = pair.absYA + aOffset;
    const y2 = pair.absYB + bOffset;
    if ((y1 < 0 && y2 < 0) || (y1 > h && y2 > h)) continue;
    draw(pair);
  }

  SVG.replaceChildren(frag);
}

function lowerBound(predicate) {
  let lo = 0;
  let hi = connectorPairs.length;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (predicate(connectorPairs[mid])) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}

function _stroke(isMinor, chars) {
  if (isMinor) return chars <= 8  ? '#c8dff5' : '#90bceb';
  return             chars <= 30  ? '#4a90d9' : '#1e5fa8';
}

export function setBarsVisible(visible) {
  barsVisible = visible;
  SVG.style.display = visible ? '' : 'none';
  if (visible) drawBars();
}

/** Full reset — clears lines and cache (used when files are cleared). */
export function clearBars() {
  SVG.innerHTML = '';
  connectorPairs = [];
  movedPairs = [];
  viewport = { aTop: 0, bTop: 0, width: 0, height: 0 };
}
