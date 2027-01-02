//! アプリの更新。配信元に新しい版があるかを確かめ、署名を検証してから入れる。

use crate::state::{Answer, AppState};
use crate::window;
use serde::Serialize;
use std::path::Path;
use std::time::Duration;
use std::{env, fs};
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
    state.refuse_while_collecting("更新して")?;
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

/// 前の更新で使ったインストーラを消す。更新の仕組みは、一時フォルダに残したままにする。
/// まだ動いているインストーラは消せないので、その次に開いたときに消える
pub fn sweep(app: &AppHandle) {
    // 開発版は更新しないので、残すこともない。普段のアプリが残したものには触らない
    if cfg!(debug_assertions) {
        return;
    }
    let name = app.package_info().name.clone();
    std::thread::spawn(move || remove_installers(&env::temp_dir(), &name));
}

/// `<名前>-<版>-updater-<6文字>` のフォルダから、`<名前>-<版>-installer.exe` だけを消す。
/// ほかのものが入ったフォルダは、中身ごと残る
fn remove_installers(temp: &Path, app: &str) {
    for dir in fs::read_dir(temp).into_iter().flatten().flatten() {
        let folder = dir.file_name();
        let Some((name, random)) = folder.to_str().and_then(|f| f.rsplit_once("-updater-")) else { continue };
        let version = name.strip_prefix(app).and_then(|n| n.strip_prefix('-'));
        let ours = version.is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
            && random.len() == 6
            && random.chars().all(|c| c.is_ascii_alphanumeric());
        // リンクの先は見ない
        if !ours || !dir.file_type().is_ok_and(|t| t.is_dir()) {
            continue;
        }
        // 消せなくても、アプリは困らない
        let _ = fs::remove_file(dir.path().join(format!("{name}-installer.exe")));
        // 空でなければ失敗する
        let _ = fs::remove_dir(dir.path());
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_installers_left_by_updates_are_removed() {
        let temp = env::temp_dir().join(format!("vrrrm-sweep-test-{}", std::process::id()));
        let put = |path: &str| {
            let path = temp.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        };
        let left = [
            "other-1.0.0-updater-AbCd12/other-1.0.0-installer.exe",
            "vrrrm-0.7.0-updater-AbCd12/memo.txt",
            "vrrrm-0.7.0-updater-long-name/vrrrm-0.7.0-installer.exe",
            "vrrrm-backup-updater-AbCd12/vrrrm-backup-installer.exe",
            "vrrrm-0.7.0-installer.exe",
        ];
        left.iter().for_each(|path| put(path));
        put("vrrrm-0.6.1-updater-x9Y8z7/vrrrm-0.6.1-installer.exe");
        put("vrrrm-0.7.0-updater-AbCd12/vrrrm-0.7.0-installer.exe");
        fs::create_dir(temp.join("vrrrm-0.5.0-updater-empty0")).unwrap();

        remove_installers(&temp, "vrrrm");

        for path in left {
            assert!(temp.join(path).is_file(), "{path} を消した");
        }
        assert!(!temp.join("vrrrm-0.6.1-updater-x9Y8z7").exists());
        assert!(!temp.join("vrrrm-0.5.0-updater-empty0").exists());
        assert!(!temp.join("vrrrm-0.7.0-updater-AbCd12/vrrrm-0.7.0-installer.exe").exists());
        fs::remove_dir_all(&temp).unwrap();
    }
}
