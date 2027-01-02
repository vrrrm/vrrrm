//! メモとお気に入りの書き出しと取り込みと、データまるごとの控え。場所は Windows の画面で人が選ぶ。

use crate::state::{Answer, AppState};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::{fs, io, io::Write};
use store::{BackupState, Imported, RestorePlan};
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
    let dialog = dialog(&window, "メモとお気に入りを書き出す", NOTES).set_file_name(name);
    let Some(path) = chosen(|| dialog.blocking_save_file())? else { return Ok(None) };
    let (text, count) = state.with_store(|s| s.export_user_data(now))?;
    replace(&path, |part| write(part, &text))?;
    Ok(Some(SavedFile { path: path.display().to_string(), memos: count.memos, favorites: count.favorites }))
}

/// 取り込んだ数。選ばずに閉じたら `None`
#[tauri::command(async)]
pub fn import_user_data(window: WebviewWindow, state: State<'_, AppState>) -> Answer<Option<Imported>> {
    let dialog = dialog(&window, "メモとお気に入りを取り込む", NOTES);
    let Some(path) = chosen(|| dialog.blocking_pick_file())? else { return Ok(None) };
    let text = read(&path).map_err(|e| format!("ファイルを読めませんでした({e})"))?;
    state.with_store(|s| s.import_user_data(&text)).map(Some)
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
pub struct SavedData {
    path: String,
    races: i64,
    memos: i64,
    favorites: i64,
    bytes: u64,
}

/// 集めたデータもメモも、まるごと1つのファイルに写す。選ばずに閉じたら `None`
#[tauri::command(async)]
pub fn save_data(window: WebviewWindow, state: State<'_, AppState>) -> Answer<Option<SavedData>> {
    let now = crate::clock::now();
    let name = format!("vrrrm-データの控え-{}.db", now.date());
    let dialog = dialog(&window, "データの控えを作る", DATA).set_file_name(name);
    let Some(path) = chosen(|| dialog.blocking_save_file())? else { return Ok(None) };
    if fs::canonicalize(&path).is_ok_and(|p| fs::canonicalize(state.path()).is_ok_and(|live| live == p)) {
        return Err("いま使っているデータの上には作れません。別の場所を選んでください".to_owned());
    }
    let saved = replace(&path, |part| state.with_store(|s| s.save_backup(part, now)))?;
    // 記録できなくても、控えはもうできている
    let _ = state.with_store(|s| s.backup_made(now));
    Ok(Some(SavedData {
        bytes: fs::metadata(&path).map_err(|e| e.to_string())?.len(),
        path: path.display().to_string(),
        races: saved.races,
        memos: saved.memos,
        favorites: saved.favorites,
    }))
}

/// 最後に控えを作った日時と、作るように知らせるか
#[tauri::command(async)]
pub fn backup_state(state: State<'_, AppState>) -> Answer<BackupState> {
    state.with_store(|s| s.backup_state(crate::clock::now()))
}

/// 控えの知らせを、しばらく出さない
#[tauri::command(async)]
pub fn put_off_backup(state: State<'_, AppState>) -> Answer<()> {
    state.with_store(|s| s.put_off_backup(crate::clock::now()))
}

/// 控えを選んで確かめ、いまのデータと比べる。まだ入れ替えない。選ばずに閉じたら `None`
#[tauri::command(async)]
pub fn plan_restore(window: WebviewWindow, state: State<'_, AppState>) -> Answer<Option<RestorePlan>> {
    state.refuse_while_collecting(RESTORE)?;
    let dialog = dialog(&window, "データの控えを選ぶ", DATA);
    let Some(path) = chosen(|| dialog.blocking_pick_file())? else { return Ok(None) };
    state.with_store(|s| s.plan_restore(&path, &state.staged())).map(Some)
}

/// `plan_restore` で確かめた控えに入れ替える。返すのは、それまでのデータを残した場所
#[tauri::command(async)]
pub fn restore(state: State<'_, AppState>) -> Answer<String> {
    state.refuse_while_collecting(RESTORE)?;
    let stem = state.path().file_stem().unwrap_or_default().to_string_lossy();
    let time = crate::clock::now().strftime("%Y-%m-%d-%H%M%S");
    let kept = state.path().with_file_name(format!("{stem}-戻す前-{time}.db"));
    state.with_store(|s| s.restore(&state.staged(), &kept))?;
    Ok(kept.display().to_string())
}

#[tauri::command(async)]
pub fn cancel_restore(state: State<'_, AppState>) -> Answer<()> {
    store::discard(&state.staged()).map_err(|e| e.to_string())
}

const RESTORE: &str = "戻して";
const NOTES: (&str, &str) = ("vrrrm の書き出し", "json");
const DATA: (&str, &str) = ("vrrrm のデータ", "db");

fn dialog(
    window: &WebviewWindow,
    title: &str,
    (kind, extension): (&str, &str),
) -> FileDialogBuilder<tauri::Wry> {
    window.dialog().file().set_parent(window).set_title(title).add_filter(kind, &[extension])
}

/// 人が選んだ場所。Windows の画面はテストから押せないので、開発版だけ、環境変数で決められる
fn chosen(ask: impl FnOnce() -> Option<FilePath>) -> Answer<Option<PathBuf>> {
    if let Some(path) = std::env::var_os("AUTORACE_PICK").filter(|_| cfg!(debug_assertions)) {
        return Ok(Some(path.into()));
    }
    ask().map(|path| path.into_path().map_err(|e| e.to_string())).transpose()
}

/// 書いている途中で失敗しても、前に書き出したファイルを壊さない。`write` は、まだないファイルに書く
fn replace<T>(path: &Path, write: impl FnOnce(&Path) -> Answer<T>) -> Answer<T> {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(".part");
    let part = path.with_file_name(name);
    let _ = fs::remove_file(&part);
    let done = write(&part).and_then(|done| fs::rename(&part, path).map_err(cannot_write).map(|()| done));
    if done.is_err() {
        let _ = fs::remove_file(&part);
    }
    done
}

fn write(path: &Path, text: &str) -> Answer<()> {
    let written = fs::File::create(path).and_then(|mut file| {
        file.write_all(text.as_bytes())?;
        file.sync_all()
    });
    written.map_err(cannot_write)
}

fn cannot_write(e: io::Error) -> String {
    format!("ファイルに書けませんでした({e})")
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
        let put = |path: &Path, text: &str| replace(path, |part| write(part, text));
        put(&path, "1").unwrap();
        put(&path, "2").unwrap();
        assert_eq!(read(&path).unwrap(), "2");
        // 同じ名前のフォルダには置き換えられない
        let folder = dir.join("フォルダ");
        fs::create_dir_all(folder.join("中身")).unwrap();
        assert!(put(&folder, "3").is_err());
        let left: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(left.len(), 2, "書きかけのファイルを残さない: {left:?}");
        assert!(read(&dir.join("ない.json")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
