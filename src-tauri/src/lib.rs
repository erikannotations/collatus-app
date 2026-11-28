pub mod engine;

use engine::collate::Alignment;
use engine::export::{ExportMeta, ExportOutput};
use engine::parse::ParsedFile;

/// Run CPU- or disk-bound work off the async runtime so the UI stays responsive.
async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| format!("Collatus's collation engine stopped unexpectedly: {e}"))?
}

#[tauri::command]
async fn parse_file(path: String, strip_tags: bool) -> Result<ParsedFile, String> {
    blocking(move || engine::parse::parse_file(&path, strip_tags)).await
}

#[tauri::command]
async fn collate(text_a: String, text_b: String) -> Result<Alignment, String> {
    blocking(move || Ok(engine::collate::collate(&text_a, &text_b))).await
}

#[tauri::command]
async fn export_result(format: String, alignment: Alignment, meta: ExportMeta) -> Result<ExportOutput, String> {
    blocking(move || engine::export::export_result(&format, &alignment, &meta)).await
}

/// Write an export to a path the user just chose in the save dialog.
#[tauri::command]
async fn write_text_file(path: String, content: String) -> Result<(), String> {
    blocking(move || std::fs::write(&path, content).map_err(|e| format!("Could not save file: {e}"))).await
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![parse_file, collate, export_result, write_text_file])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
