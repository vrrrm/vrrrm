#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use serde::Serialize;
use std::{error::Error, path::PathBuf, sync::Mutex};
use store::{Store, StoreError};
use tauri::{Manager, State};

/// 開けなかったときも画面を出し、理由を見せる
struct AppState {
    store: Mutex<Result<Store, String>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Overview {
    schema_version: i64,
    raw_responses: i64,
    races: i64,
    players: i64,
}

#[tauri::command]
fn overview(state: State<'_, AppState>) -> Result<Overview, String> {
    let guard =
        state.store.lock().map_err(|_| "内部エラーが起きました。アプリを再起動してください".to_owned())?;
    let o = guard.as_ref().map_err(Clone::clone)?.overview().map_err(|e| e.to_string())?;
    Ok(Overview {
        schema_version: o.schema_version,
        raw_responses: o.raw_responses,
        races: o.races,
        players: o.players,
    })
}

fn open_store(path: &std::path::Path) -> Result<Store, StoreError> {
    let mut store = Store::open(path)?;
    if store.needs_rebuild()? {
        store.rebuild()?;
    }
    Ok(store)
}

fn database_path(app: &tauri::App) -> Result<PathBuf, Box<dyn Error>> {
    // 開発中に普段のデータと分けるため、環境変数で場所を変えられる
    if let Some(path) = std::env::var_os("AUTORACE_DB") {
        return Ok(path.into());
    }
    Ok(app.path().app_data_dir()?.join("autorace.db"))
}

fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let store = open_store(&database_path(app)?).map_err(|e| e.to_string());
            app.manage(AppState { store: Mutex::new(store) });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![overview])
        .run(tauri::generate_context!())
        .expect("アプリを起動できませんでした");
}
