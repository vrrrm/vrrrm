//! 人が選んだ設定。

use crate::state::{Answer, AppState};
use serde::Serialize;
use tauri::State;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// 公式の予想とコメントも保存する
    keep_predictions: bool,
    /// アプリを開いたときに、新しい版を確かめる
    check_updates: bool,
}

#[tauri::command(async)]
pub fn settings(state: State<'_, AppState>) -> Answer<Settings> {
    state.with_store(|s| {
        Ok(Settings { keep_predictions: s.keeps_predictions()?, check_updates: s.checks_updates()? })
    })
}

#[tauri::command(async)]
pub fn set_keep_predictions(state: State<'_, AppState>, on: bool) -> Answer<()> {
    state.with_store(|s| s.set_keeps_predictions(on))
}

/// オッズが足りない日を、何日前まで並べるか。`None` なら、見つかったすべて
#[tauri::command(async)]
pub fn set_gap_days(state: State<'_, AppState>, within: Option<i64>) -> Answer<()> {
    if state.with_store(|s| s.set_gap_days(within))? {
        Ok(())
    } else {
        Err("この日数は選べません".to_owned())
    }
}

#[tauri::command(async)]
pub fn set_check_updates(state: State<'_, AppState>, on: bool) -> Answer<()> {
    state.with_store(|s| s.set_checks_updates(on))
}
