//! 「このアプリについて」に出すライセンス文。

use crate::state::Answer;
use serde::Serialize;
use tauri::{AppHandle, Manager, path::BaseDirectory};

/// `npm run release` が作り、インストーラに入れるファイル
const PARTS: &str = "THIRD-PARTY-LICENSES.txt";

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
pub struct Licenses {
    /// このアプリのライセンス
    app: &'static str,
    /// 組み込んでいる部品のライセンス。配布用に作った版にだけある
    parts: Option<String>,
}

#[tauri::command]
pub async fn licenses(app: AppHandle) -> Answer<Licenses> {
    let explain = |e: &dyn std::fmt::Display| format!("部品のライセンスを読めませんでした({e})");
    let path = app.path().resolve(PARTS, BaseDirectory::Resource).map_err(|e| explain(&e))?;
    let parts = match std::fs::read_to_string(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(explain(&e)),
    };
    Ok(Licenses { app: include_str!("../../LICENSE"), parts })
}
