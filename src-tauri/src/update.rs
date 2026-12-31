//! アプリの更新。配信元に新しい版があるかを確かめ、署名を検証してから入れる。

use crate::state::{Answer, AppState};
use crate::window;
use serde::Serialize;
use std::time::Duration;
use tauri::{AppHandle, State, ipc::Channel};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AppInfo {
    version: String,
    /// 更新を確かめられるか。開発版と、配信元を決めていない版ではできない
    updatable: bool,
    /// アプリを開いたときに確かめるか
    check_on_start: bool,
}

#[tauri::command(async)]
pub fn app_info(app: AppHandle, state: State<'_, AppState>) -> AppInfo {
    let has_source = !matches!(app.updater(), Err(Error::EmptyEndpoints));
    let updatable = has_source && !cfg!(debug_assertions);
    // データを開けないのは、古いアプリで開いたからかもしれない。設定を読めなければ確かめる
    let wanted = state.with_store(|s| s.checks_updates()).unwrap_or(true);
    AppInfo {
        version: app.package_info().version.to_string(),
        updatable,
        check_on_start: updatable && wanted,
    }
}

/// 新しい版の番号。なければ `None`
#[tauri::command]
pub async fn update_check(app: AppHandle) -> Answer<Option<String>> {
    Ok(find(&app).await?.map(|u| u.version))
}

/// 新しい版を入れて、開き直す。`progress` にはダウンロードの割合(%)を送る
#[tauri::command]
pub async fn update_install(app: AppHandle, state: State<'_, AppState>, progress: Channel<u8>) -> Answer<()> {
    state.refuse_while_collecting()?;
    let update = find(&app).await?.ok_or("新しい版はありません")?;
    let (mut got, mut shown) = (0, 0);
    let on_chunk = |chunk: usize, total: Option<u64>| {
        got += chunk as u64;
        let percent = total.filter(|t| *t > 0).map_or(0, |t| (got * 100 / t).min(100) as u8);
        if percent > shown {
            shown = percent;
            // 送れなくても、更新は続けられる
            let _ = progress.send(percent);
        }
    };
    // 署名が合わなければ、ここで失敗する
    let installer = update.download(on_chunk, || {}).await.map_err(explain)?;
    // ダウンロードの間に始まった収集があれば、送るのを止める。残りは開き直した後に再開できる
    state.pause_if_collecting();
    window::save(&app);
    // Windows では、ここでアプリが終わり、インストーラが新しい版を開く
    update.install(installer).map_err(explain)?;
    app.restart()
}

async fn find(app: &AppHandle) -> Answer<Option<Update>> {
    let updater = app.updater_builder().timeout(Duration::from_secs(20)).build().map_err(explain)?;
    updater.check().await.map_err(explain)
}

fn explain(e: Error) -> String {
    match e {
        Error::EmptyEndpoints => "更新の配信元が決まっていません".to_owned(),
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => {
            format!("配布元の署名を確かめられないので、更新しませんでした({e})")
        }
        Error::Reqwest(_) | Error::Network(_) => format!("更新の配信元につながりませんでした({e})"),
        Error::ReleaseNotFound => "更新の配信元に、新しい版の情報がありません".to_owned(),
        _ => format!("更新できませんでした({e})"),
    }
}
