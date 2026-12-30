//! 旧アプリのデータの取り込み。旧アプリの DB は読むだけで、サイトにも送らない。

use crate::state::{Answer, AppState};
use store::{Imported, Legacy, LegacySummary};
use tauri::{Manager, State};

/// 旧アプリがデータを置く場所
const OLD_DB: &str = "com.shimomo.nobrake/nobrake.db";

/// 最初から入れておくファイルの場所。あるとは限らない
#[tauri::command(async)]
pub fn legacy_path(app: tauri::AppHandle) -> Answer<String> {
    let dir = app.path().data_dir().map_err(|e| e.to_string())?;
    // 区切りの文字を、この OS のものにそろえる
    let path: std::path::PathBuf = dir.join(OLD_DB).components().collect();
    Ok(path.display().to_string())
}

#[tauri::command(async)]
pub fn legacy_summary(path: String) -> Answer<LegacySummary> {
    open(&path)?.summary().map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn legacy_import(state: State<'_, AppState>, path: String, with_races: bool) -> Answer<Imported> {
    let old = open(&path)?;
    // 取り込みの間は書き込みを独占するので、収集が待ちきれずに失敗する
    state.refuse_while_collecting("取り込んで")?;
    state.with_store(|s| s.import_legacy(&old, with_races, store::jst_now()))
}

/// エクスプローラーの「パスのコピー」は、引用符で囲んだ形になる
fn open(path: &str) -> Answer<Legacy> {
    Legacy::open(path.trim().trim_matches('"').as_ref()).map_err(|e| e.to_string())
}
