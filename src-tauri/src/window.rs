//! 窓の大きさと位置を覚える。

use std::path::{Path, PathBuf};
use tauri::{App, AppHandle, Manager, Wry, plugin::TauriPlugin};
use tauri_plugin_window_state::{AppHandleExt, Builder, StateFlags};

/// 見えているかどうかは覚えない。隠れたまま開くことがないようにする
const REMEMBERED: StateFlags = StateFlags::SIZE.union(StateFlags::POSITION).union(StateFlags::MAXIMIZED);

/// 閉じるときに保存し、開くときに戻す。前の場所に画面がなければ、大きさだけを戻す
pub fn plugin() -> TauriPlugin<Wry> {
    let database = std::env::var_os("AUTORACE_DB").map(PathBuf::from);
    Builder::new().with_state_flags(REMEMBERED).with_filename(file(database.as_deref())).build()
}

/// データベースと同じ場所に置く。別のデータで試すときに、普段の窓の大きさを変えない
fn file(database: Option<&Path>) -> String {
    database
        .and_then(|path| std::path::absolute(path.with_extension("window.json")).ok())
        .and_then(|path| path.into_os_string().into_string().ok())
        .unwrap_or_else(|| "window.json".to_owned())
}

/// 初めは隠しておき、前の大きさと位置に戻してから出す。出てから動くのを見せない
pub fn show(app: &App) {
    for window in app.webview_windows().values() {
        let _ = window.show();
    }
}

/// 更新で入れ替わるときは、閉じる合図が来ないまま終わるので、先に保存する。できなくても、更新は続ける
pub fn save(app: &AppHandle) {
    let _ = app.save_window_state(REMEMBERED);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_sits_next_to_the_database() {
        assert_eq!(file(None), "window.json", "決まった場所の中の名前");
        let other = file(Some(Path::new("trial/demo.db")));
        assert!(Path::new(&other).is_absolute(), "{other}");
        assert!(Path::new(&other).ends_with("trial/demo.window.json"), "{other}");
    }
}
