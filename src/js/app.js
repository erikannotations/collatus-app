/**
 * app.js — top-level controller.
 *
 * Manages state for both witnesses, file ingestion (drag-and-drop + picker),
 * the XML import modal, collation, and rendering.
 */
import { parseFile, collate } from './ipc.js';
import { renderAlignment } from './viewer.js';
import { buildBarCache, drawBars, clearBars, setBarsVisible } from './connectors.js';
import { setExportData, initExportButtons } from './export.js';
import { initSyncScroll } from './sync.js';
import { initFind, resetFind } from './find.js';
import { open } from '@tauri-apps/plugin-dialog';
import { getCurrentWebview } from '@tauri-apps/api/webview';

// ── State ────────────────────────────────────────────────────
const state = {
  a: { path: null, filename: null, text: null },
  b: { path: null, filename: null, text: null },
  alignment: null,
};

let pendingXml = null; // set before the XML modal opens

// ── Init ─────────────────────────────────────────────────────
document.addEventListener('DOMContentLoaded', () => {
  initDrop('a');
  initDrop('b');
  initTauriDrop();
  initFilePicker('a');
  initFilePicker('b');
  document.getElementById('load-sample').addEventListener('click', loadSample);
  initClearButtons();
  initXmlModal();
  initExportButtons();
  initFind();
  document.getElementById('error-dismiss').addEventListener('click', hideError);

  document.getElementById('show-minor').addEventListener('change', e => {
    const contentA = document.getElementById('content-a');
    const contentB = document.getElementById('content-b');
    if (e.target.checked) {
      contentA.classList.remove('hide-minor');
      contentB.classList.remove('hide-minor');
    } else {
      contentA.classList.add('hide-minor');
      contentB.classList.add('hide-minor');
    }
    // Re-measure after the class change in case it affected layout, so bars
    // never point at stale positions.
    if (state.alignment) requestAnimationFrame(() => { buildBarCache(); drawBars(); });
  });

  document.getElementById('show-connectors').addEventListener('change', e => {
    setBarsVisible(e.target.checked);
  });

  // Debounce resize: wait for layout to settle before remeasuring token positions.
  let resizeTimer = null;
  window.addEventListener('resize', () => {
    if (!state.alignment) return;
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      requestAnimationFrame(() => { buildBarCache(); drawBars(); });
    }, 120);
  });

  // Redraw bars on every scroll frame via rAF. buildBarCache() pre-computed
  // absolute token positions so drawBars() only needs 3 container rects +
  // arithmetic — cheap enough for continuous redraws.
  let rafPending = false;
  const onPaneScroll = () => {
    if (rafPending || !state.alignment) return;
    rafPending = true;
    requestAnimationFrame(() => { rafPending = false; drawBars(); });
  };
  document.getElementById('content-a').addEventListener('scroll', onPaneScroll);
  document.getElementById('content-b').addEventListener('scroll', onPaneScroll);
});

// ── Drop zones ───────────────────────────────────────────────
function initDrop(side) {
  const zone = document.getElementById(`drop-${side}`);
  zone.addEventListener('dragover', e => {
    e.preventDefault();
    zone.classList.add('drag-over');
  });
  zone.addEventListener('dragleave', () => {
    zone.classList.remove('drag-over');
  });
}

// Tauri v2 provides file paths via onDragDropEvent, not via DataTransfer.
function initTauriDrop() {
  getCurrentWebview().onDragDropEvent(async event => {
    const payload = event.payload;
    if (payload.type === 'drop') {
      if (!payload.paths || payload.paths.length === 0) return;

      // Primary: check which zone has the drag-over class (set by DOM dragover events).
      let side = null;
      for (const s of ['a', 'b']) {
        if (document.getElementById(`drop-${s}`).classList.contains('drag-over')) {
          side = s;
          break;
        }
      }
      // Fallback: use raw x position (Tauri gives logical coords on macOS).
      if (!side) side = payload.position.x < window.innerWidth / 2 ? 'a' : 'b';

      document.getElementById(`drop-${side}`).classList.remove('drag-over');
      const path = payload.paths[0];
      const filename = path.split(/[/\\]/).pop();
      await handleFile(side, path, filename);
    } else if (payload.type === 'leave') {
      document.getElementById('drop-a').classList.remove('drag-over');
      document.getElementById('drop-b').classList.remove('drag-over');
    }
  });
}

// ── File picker ──────────────────────────────────────────────
function initFilePicker(side) {
  document.getElementById(`pick-${side}`).addEventListener('click', async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: 'Text files', extensions: ['txt', 'xml'] }],
    });
    if (typeof selected === 'string') {
      const filename = selected.split(/[/\\]/).pop();
      await handleFile(side, selected, filename);
    }
  });
}

// ── File handling ────────────────────────────────────────────
async function handleFile(side, path, filename) {
  const lower = filename.toLowerCase();
  if (!lower.endsWith('.txt') && !lower.endsWith('.xml')) {
    showError(`"${filename}" is not a supported file type. Please use a .txt or .xml file.`);
    return;
  }
  if (lower.endsWith('.xml')) {
    pendingXml = { side, path, filename };
    showXmlModal();
    return;
  }
  await loadFile(side, path, filename, false);
}

function showPreview(side, text) {
  const content = document.getElementById(`content-${side}`);
  content.innerHTML = '';
  text.split('\n').forEach((line, i, arr) => {
    content.appendChild(document.createTextNode(line));
    if (i < arr.length - 1) content.appendChild(document.createElement('br'));
  });
  document.getElementById(`drop-${side}`).classList.add('hidden');
  content.classList.remove('hidden');
  resetFind();
}

function setWitness(side, path, filename, text) {
  state[side] = { path, filename, text };
  document.getElementById(`filename-${side}`).textContent = filename;
  document.querySelector(`.btn-clear[data-side="${side}"]`).classList.remove('hidden');
  document.getElementById('load-sample').classList.add('hidden');
  showPreview(side, text);
}

async function loadSample() {
  const button = document.getElementById('load-sample');
  button.disabled = true;
  hideError();
  try {
    const [a, b] = await Promise.all([
      import('../../samples/Frankenstein_1818.txt?raw'),
      import('../../samples/Frankenstein_1831.txt?raw'),
    ]);
    if (state.a.text || state.b.text) return;
    setWitness('a', null, 'Frankenstein_1818.txt', a.default);
    setWitness('b', null, 'Frankenstein_1831.txt', b.default);
    await runCollation();
  } catch (err) {
    console.error(err);
    showError('The Frankenstein sample texts could not be loaded.');
  } finally {
    button.disabled = false;
  }
}

async function loadFile(side, path, filename, stripTags) {
  showStatus('Loading\u2026');
  hideError();
  try {
    const result = await parseFile(path, stripTags);
    if (!result.text || result.text.trim() === '') {
      showError(`"${filename}" appears to be empty. Please choose a file with text content.`);
      return;
    }
    setWitness(side, path, filename, result.text);

    if (state.a.text && state.b.text) {
      await runCollation();
    }
  } catch (err) {
    console.error(err);
    const msg = String(err);
    if (msg.includes('Could not parse XML') || msg.includes('XMLSyntax'))
      showError('This XML file could not be parsed. Check that it is a valid, well-formed .xml file.');
    else if (msg.includes('not found') || msg.includes('No such file'))
      showError('File not found. It may have been moved or deleted.');
    else
      showError('This file could not be opened. Only .txt and .xml files are supported.');
  } finally {
    hideStatus();
  }
}

// ── Collation ────────────────────────────────────────────────
async function runCollation() {
  const totalChars = (state.a.text?.length ?? 0) + (state.b.text?.length ?? 0);
  const statusMsg = totalChars > 1_000_000
    ? 'Collating large texts\u2026 this may take a few minutes'
    : 'Collating\u2026 this step should take less than a minute';
  showStatus(statusMsg);
  clearBars();
  const { a, b } = state;
  try {
    const alignment = await collate(a.text, b.text);
    if (state.a !== a || state.b !== b) return;
    state.alignment = alignment;
    renderAlignment(alignment);
    resetFind();
    initSyncScroll();

    document.getElementById('export-controls').classList.remove('hidden');
    setExportData(alignment, {
      filename_a: state.a.filename,
      filename_b: state.b.filename,
    });

    // Wait two frames for the DOM to fully settle (including export-controls becoming
    // visible and shifting layout) before measuring token positions for the gutter bars
    requestAnimationFrame(() => requestAnimationFrame(() => {
      buildBarCache();
      drawBars();
    }));
  } catch (err) {
    console.error(err);
    const msg = String(err);
    if (msg.includes('engine stopped'))
      showError('Collatus could not start its collation engine. Try restarting the app.');
    else
      showError('Collation failed. Try clearing the files and loading them again.');
  } finally {
    hideStatus();
  }
}

// ── Clear buttons ────────────────────────────────────────────
function initClearButtons() {
  document.querySelectorAll('.btn-clear').forEach(btn => {
    btn.addEventListener('click', () => {
      const side = btn.dataset.side;
      state[side] = { path: null, filename: null, text: null };
      state.alignment = null;

      document.getElementById(`filename-${side}`).textContent = '';
      const content = document.getElementById(`content-${side}`);
      content.classList.add('hidden');
      content.innerHTML = '';
      document.getElementById(`drop-${side}`).classList.remove('hidden');
      btn.classList.add('hidden');

      // If the other pane still has a file loaded, revert it to plain preview
      // (the collated/highlighted view is no longer valid without both witnesses).
      const otherSide = side === 'a' ? 'b' : 'a';
      if (state[otherSide].text) showPreview(otherSide, state[otherSide].text);
      else document.getElementById('load-sample').classList.remove('hidden');

      document.getElementById('export-controls').classList.add('hidden');
      clearBars();
      resetFind();
    });
  });
}

// ── XML modal ────────────────────────────────────────────────
function initXmlModal() {
  document.getElementById('xml-confirm').addEventListener('click', async () => {
    const mode = document.querySelector('input[name="xml-mode"]:checked').value;
    hideXmlModal();
    if (pendingXml) {
      const { side, path, filename } = pendingXml;
      pendingXml = null;
      await loadFile(side, path, filename, mode === 'strip');
    }
  });

  document.getElementById('xml-cancel').addEventListener('click', () => {
    pendingXml = null;
    hideXmlModal();
  });
}

function showXmlModal() { document.getElementById('xml-modal').classList.remove('hidden'); }
function hideXmlModal() { document.getElementById('xml-modal').classList.add('hidden'); }

// ── Status ────────────────────────────────────────────────────
function showStatus(msg) {
  document.getElementById('status-message').textContent = msg;
  document.getElementById('status-bar').classList.remove('hidden');
}
function hideStatus() {
  document.getElementById('status-bar').classList.add('hidden');
}

// ── Error banner ──────────────────────────────────────────────
function showError(msg) {
  document.getElementById('error-message').textContent = msg;
  document.getElementById('error-banner').classList.remove('hidden');
}
function hideError() {
  document.getElementById('error-banner').classList.add('hidden');
}
