//! 人が選んだ設定。

use crate::state::{Answer, AppState};
use serde::Serialize;
use store::TextSize;
use tauri::{AppHandle, Manager, State};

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

/// オッズや結果が足りない日の並びを、開いておくか
#[tauri::command(async)]
pub fn set_gaps_open(state: State<'_, AppState>, open: bool) -> Answer<()> {
    state.with_store(|s| s.set_gaps_open(open))
}

#[tauri::command(async)]
pub fn text_size(state: State<'_, AppState>) -> Answer<TextSize> {
    state.with_store(|s| s.text_size())
}

#[tauri::command(async)]
pub fn set_text_size(app: AppHandle, state: State<'_, AppState>, percent: i64) -> Answer<()> {
    if !state.with_store(|s| s.set_text_size(percent))? {
        return Err("この大きさは選べません".to_owned());
    }
    resize_text(&app, percent)
}

/// 覚えてある文字の大きさで開く。読めなければ、初めの大きさのままにする
pub fn restore_text_size(app: &AppHandle) {
    if let Ok(size) = app.state::<AppState>().with_store(|s| s.text_size()) {
        let _ = resize_text(app, size.percent);
    }
}

/// ブラウザの拡大と同じで、文字だけでなく、表やグラフも一緒に変わる
fn resize_text(app: &AppHandle, percent: i64) -> Answer<()> {
    for window in app.webview_windows().values() {
        window
            .set_zoom(percent as f64 / 100.0)
            .map_err(|e| format!("文字の大きさを変えられませんでした。{e}"))?;
    }
    Ok(())
}

#[tauri::command(async)]
pub fn set_check_updates(state: State<'_, AppState>, on: bool) -> Answer<()> {
    state.with_store(|s| s.set_checks_updates(on))
}
