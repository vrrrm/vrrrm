#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("データベースの処理に失敗しました: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("応答を解析できません: {0}")]
    Parse(#[from] parse::ParseError),
    #[error("ファイルを読み書きできません: {0}")]
    Io(#[from] std::io::Error),
    #[error("原本の JSON が壊れています: {0}")]
    Json(#[from] serde_json::Error),
    #[error("このデータベースは新しい版のアプリで作られています(版 {found}、対応は {supported} まで)")]
    TooNew { found: i64, supported: i64 },
    #[error("このファイルは取り込めません: {0}")]
    BadBackup(String),
    #[error("このファイルは、新しい版のアプリで書き出されています。アプリを更新してから取り込んでください")]
    NewBackup,
    #[error("ほかの処理がデータを使っています。少し待ってから、もう一度押してください")]
    Busy,
}
