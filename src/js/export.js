/**
 * export.js — wires export buttons to the engine, then saves via Tauri dialog.
 */
import { exportResult, writeTextFile } from './ipc.js';
import { save } from '@tauri-apps/plugin-dialog';

let _alignment = null;
let _meta = null;

export function setExportData(alignment, meta) {
  _alignment = alignment;
  _meta = meta;
}

export function initExportButtons() {
  document.querySelectorAll('.btn-export').forEach(btn => {
    btn.addEventListener('click', async () => {
      if (!_alignment) return;
      const format = btn.dataset.format;
      try {
        const result = await exportResult(format, _alignment, _meta);
        const savePath = await save({ defaultPath: result.filename });
        if (savePath) {
          await writeTextFile(savePath, result.content);
        }
      } catch (err) {
        console.error('Export failed:', err);
        alert(`Export failed: ${err}`);
      }
    });
  });
}
