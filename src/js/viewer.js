/**
 * viewer.js — renders alignment tokens into the two panes.
 *
 * Each word gets <span data-slot="N" class="tok …">; words that belong to an
 * edit (ALIGNMENT.md §5.3) also get data-edit="E", a colour class by edit
 * kind, and a tooltip naming the kind of edit. The connector layer draws one
 * bar per edit; sync.js uses data-slot pairs to keep the panes aligned.
 */

const CONTENT_A = document.getElementById('content-a');
const CONTENT_B = document.getElementById('content-b');

const LABELS = {
  insertion: 'Only in B',
  deletion: 'Only in A',
  capitalization: 'Capitalization',
  whitespace: 'Spacing',
  italics: 'Italics',
  hyphenation: 'Hyphenation',
  punctuation: 'Punctuation',
  numbers: 'Numbers',
  combined: 'Combined minor changes',
  condensation: 'Shortened',
  expansion: 'Lengthened',
  substitution: 'Changed wording',
  transposition: 'Moved passage',
};

function describe(edit) {
  const label = LABELS[edit.type] || edit.type;
  const minor = edit.category === 'script-identifiable' ? ' (minor)' : '';
  return `${label}${minor} · ${edit.id}`;
}

export function renderAlignment(alignment) {
  const tokens = alignment.tokens;
  const edits = alignment.edits || [];
  const fragA = document.createDocumentFragment();
  const fragB = document.createDocumentFragment();

  tokens.forEach((tok, i) => {
    const edit = tok.e != null ? edits[tok.e] : null;
    const moved = edit && edit.type === 'transposition';
    for (const side of ['a', 'b']) {
      const cell = tok[side];
      if (!cell) continue;
      const frag = side === 'a' ? fragA : fragB;
      if (/^\n+$/.test(cell.t)) {
        appendBreaksTo(frag, cell.t);
        continue;
      }
      let cls = '';
      if (moved) cls = 'tok-moved';
      else if (tok.status === 'variant') cls = 'tok-variant';
      else if (tok.status === 'del' && side === 'a') cls = 'tok-del';
      else if (tok.status === 'add' && side === 'b') cls = 'tok-add';
      const span = makeSpan(cell.t, cls, i, side, tok.minor);
      if (edit) {
        span.dataset.edit = tok.e;
        if (moved && edit.partner != null) span.dataset.partner = edit.partner;
        span.title = describe(edit);
      }
      frag.appendChild(span);
      frag.appendChild(document.createTextNode(' '));
    }
  });

  CONTENT_A.replaceChildren(fragA);
  CONTENT_B.replaceChildren(fragB);

  document.getElementById('drop-a').classList.add('hidden');
  document.getElementById('drop-b').classList.add('hidden');
  CONTENT_A.classList.remove('hidden');
  CONTENT_B.classList.remove('hidden');
}

function appendBreaksTo(container, text) {
  const count = (text.match(/\n/g) || []).length;
  for (let i = 0; i < count; i++) container.appendChild(document.createElement('br'));
}

function makeSpan(text, cls, slot, side, minor) {
  const span = document.createElement('span');
  const classes = ['tok'];
  if (cls) classes.push(cls);
  if (minor) classes.push('minor-edit');
  span.className = classes.join(' ');
  span.dataset.slot = slot;
  span.dataset.side = side;
  span.textContent = text;
  return span;
}
