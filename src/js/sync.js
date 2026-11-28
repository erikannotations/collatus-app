/**
 * sync.js — synchronized scrolling between the two pane content areas.
 *
 * Keeps corresponding aligned tokens at the same vertical position in both
 * panes. Uses binary search to find the first visible token efficiently, then
 * looks up its counterpart via a pre-built slot map.
 */

let spansA = [];
let spansB = [];
let slotMapA = new Map(); // slot → span in pane A
let slotMapB = new Map(); // slot → span in pane B
let syncLock = false;     // true while programmatically scrolling the peer
let rafPending = false;   // true while a rAF sync is queued
let initialized = false;  // event listeners added once only

/**
 * Call this after each collation is rendered.
 * Caches the span lists/maps and (on first call) attaches scroll listeners.
 */
export function initSyncScroll() {
  spansA = Array.from(document.querySelectorAll('#content-a span[data-slot]'));
  spansB = Array.from(document.querySelectorAll('#content-b span[data-slot]'));
  slotMapA = new Map(spansA.map(s => [s.dataset.slot, s]));
  slotMapB = new Map(spansB.map(s => [s.dataset.slot, s]));

  if (initialized) return;
  initialized = true;

  const contentA = document.getElementById('content-a');
  const contentB = document.getElementById('content-b');

  contentA.addEventListener('scroll', () => {
    if (syncLock || rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => {
      rafPending = false;
      doSync(contentA, spansA, contentB, slotMapB);
    });
  });

  contentB.addEventListener('scroll', () => {
    if (syncLock || rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => {
      rafPending = false;
      doSync(contentB, spansB, contentA, slotMapA);
    });
  });
}

/**
 * Scroll toContent so that the peer of the first visible token in fromContent
 * appears at the same vertical offset within the pane.
 */
function doSync(fromContent, fromSpans, toContent, toPeerMap) {
  if (fromSpans.length === 0) return;

  const containerTop = fromContent.getBoundingClientRect().top;

  // Binary search: find the first span at or below the visible top.
  let lo = 0, hi = fromSpans.length - 1;
  while (lo < hi) {
    const mid = (lo + hi) >> 1;
    if (fromSpans[mid].getBoundingClientRect().top < containerTop) {
      lo = mid + 1;
    } else {
      hi = mid;
    }
  }

  // Walk forward until we find a slot that exists in the peer pane
  // (skips tokens that are pure additions or deletions with no counterpart).
  let topSpan = null, peerSpan = null;
  for (let i = lo; i < fromSpans.length; i++) {
    const peer = toPeerMap.get(fromSpans[i].dataset.slot);
    if (peer) {
      topSpan = fromSpans[i];
      peerSpan = peer;
      break;
    }
  }
  if (!topSpan) return;

  // How far below the pane top is the first visible token?
  const topOffset = topSpan.getBoundingClientRect().top - containerTop;

  // Absolute position of the peer span within toContent's scroll area.
  const peerAbsTop = peerSpan.getBoundingClientRect().top
    - toContent.getBoundingClientRect().top
    + toContent.scrollTop;

  // Scroll the peer pane so its token sits at the same vertical offset.
  syncLock = true;
  toContent.scrollTop = peerAbsTop - topOffset;
  requestAnimationFrame(() => { syncLock = false; });
}
