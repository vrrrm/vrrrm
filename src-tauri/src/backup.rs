//! メモとお気に入りを、1つのファイルに書き出し、取り込む。場所は Windows の画面で人が選ぶ。

use crate::state::{Answer, AppState};
use serde::Serialize;
use std::{fs, io, io::Write, path::Path};
use store::Imported;
use tauri::{State, WebviewWindow};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder, FilePath};

/// 間違えて選んだ大きなファイルを、読み込まないため
const MAX_BYTES: u64 = 50_000_000;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
pub struct SavedFile {
    path: String,
    memos: usize,
    favorites: usize,
}

/// 書き出したファイルの場所と数。選ばずに閉じたら `None`
#[tauri::command(async)]
pub fn export_user_data(window: WebviewWindow, state: State<'_, AppState>) -> Answer<Option<SavedFile>> {
    let now = crate::clock::now();
    let name = format!("vrrrm-メモとお気に入り-{}.json", now.date());
    let chosen = dialog(&window, "メモとお気に入りを書き出す").set_file_name(name).blocking_save_file();
    let Some(chosen) = chosen else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    let (text, count) = state.with_store(|s| s.export_user_data(now))?;
    replace(&path, &text).map_err(|e| format!("ファイルに書けませんでした({e})"))?;
    Ok(Some(SavedFile { path: path.display().to_string(), memos: count.memos, favorites: count.favorites }))
}

/// 取り込んだ数。選ばずに閉じたら `None`
#[tauri::command(async)]
pub fn import_user_data(window: WebviewWindow, state: State<'_, AppState>) -> Answer<Option<Imported>> {
    let chosen: Option<FilePath> = dialog(&window, "メモとお気に入りを取り込む").blocking_pick_file();
    let Some(chosen) = chosen else { return Ok(None) };
    let path = chosen.into_path().map_err(|e| e.to_string())?;
    let text = read(&path).map_err(|e| format!("ファイルを読めませんでした({e})"))?;
    state.with_store(|s| s.import_user_data(&text)).map(Some)
}

fn dialog(window: &WebviewWindow, title: &str) -> FileDialogBuilder<tauri::Wry> {
    window.dialog().file().set_parent(window).set_title(title).add_filter("vrrrm の書き出し", &["json"])
}

/// 書いている途中で失敗しても、前に書き出したファイルを壊さない
fn replace(path: &Path, text: &str) -> io::Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let part = path.with_file_name(name);
    let written = fs::File::create(&part).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    let done = written.and_then(|()| fs::rename(&part, path));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

fn read(path: &Path) -> io::Result<String> {
    if fs::metadata(path)?.len() > MAX_BYTES {
        return Err(io::Error::other("大きすぎます"));
    }
    fs::read_to_string(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_write_keeps_the_old_file() {
        let dir = std::env::temp_dir().join(format!("vrrrm-backup-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("メモ.json");
        replace(&path, "1").unwrap();
        replace(&path, "2").unwrap();
        assert_eq!(read(&path).unwrap(), "2");
        // 同じ名前のフォルダには置き換えられない
        let folder = dir.join("フォルダ");
        fs::create_dir_all(folder.join("中身")).unwrap();
        assert!(replace(&folder, "3").is_err());
        let left: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left.len(), 2, "書きかけのファイルを残さない: {left:?}");
        assert!(read(&dir.join("ない.json")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
