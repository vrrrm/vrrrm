#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod about;
mod alert;
mod backup;
mod clock;
mod collect;
mod settings;
mod state;
mod update;
mod view;
mod window;

use state::AppState;
use std::{error::Error, path::PathBuf};
use tauri::Manager;

/// サイトに名乗る名前。ブラウザのふりはしない
const USER_AGENT: &str = concat!("vrrrm/", env!("CARGO_PKG_VERSION"));

fn database_path(app: &tauri::App) -> Result<PathBuf, Box<dyn Error>> {
    // 開発中に普段のデータと分けるため、環境変数で場所を変えられる
    if let Some(path) = std::env::var_os("AUTORACE_DB") {
        return Ok(path.into());
    }
    Ok(app.path().app_data_dir()?.join("autorace.db"))
}

/// 画面のテストでは、開発版だけ、WebView2 の開発者用の口を開ける。
/// 環境変数で WebView2 に直接頼む方法は、管理者で動いていると無視される(GitHub Actions がそう)
fn context() -> tauri::Context {
    let mut context = tauri::generate_context!();
    let port = std::env::var("AUTORACE_DEBUG_PORT").ok().and_then(|p| p.parse::<u16>().ok());
    if let Some(port) = port.filter(|_| cfg!(debug_assertions)) {
        for window in &mut context.config_mut().app.windows {
            // 指定すると wry の初期値が消えるので、同じものを付け直す
            window.additional_browser_args = Some(format!(
                "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --remote-debugging-port={port}"
            ));
        }
    }
    context
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(window::plugin())
        .setup(|app| {
            window::show(app);
            app.manage(AppState::open(&database_path(app)?));
            settings::restore_text_size(app.handle());
            alert::start(app.handle().clone());
            update::sweep(app.handle());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            view::today,
            view::day_months,
            view::days,
            view::odds_gaps,
            view::result_gaps,
            view::day,
            view::meeting,
            view::race,
            view::open_result_page,
            view::odds_history,
            view::set_memo,
            view::set_player_memo,
            view::memos,
            view::players,
            view::player,
            view::compare,
            view::set_favorite,
            view::search_choices,
            view::search,
            view::search_races,
            alert::alerts,
            alert::add_alert,
            alert::remove_alert,
            alert::set_alert_minutes,
            alert::try_alert,
            collect::overview,
            collect::collector_status,
            collect::collect_today,
            collect::collect_recent,
            collect::plan_range,
            collect::collect_range,
            collect::collect_gaps,
            collect::collect_player,
            collect::fetch_today,
            collect::fetch_recent,
            collect::fetch_odds,
            collect::fetch_race,
            collect::fetch_players,
            collect::fetch_profile,
            collect::collector_pause,
            collect::collector_resume,
            collect::collector_clear,
            backup::export_user_data,
            backup::import_user_data,
            backup::save_data,
            backup::backup_state,
            backup::put_off_backup,
            backup::plan_restore,
            backup::restore,
            backup::cancel_restore,
            settings::settings,
            settings::set_keep_predictions,
            settings::set_check_updates,
            settings::set_gap_days,
            settings::set_gaps_open,
            settings::text_size,
            settings::set_text_size,
            about::licenses,
            update::app_info,
            update::update_check,
            update::update_install,
        ])
        .run(context())
        .expect("アプリを起動できませんでした");
}
