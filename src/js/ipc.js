/**
 * ipc.js — Tauri command wrappers.
 * All functions return promises resolving with the Rust engine's result.
 */
import { invoke } from '@tauri-apps/api/core';

export async function parseFile(path, stripTags) {
  return invoke('parse_file', { path, stripTags });
}

export async function collate(textA, textB) {
  return invoke('collate', { textA, textB });
}

export async function exportResult(format, alignment, meta) {
  return invoke('export_result', { format, alignment, meta });
}

export async function writeTextFile(path, content) {
  return invoke('write_text_file', { path, content });
}
