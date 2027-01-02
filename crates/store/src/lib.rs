//! 原本と、そこから作る表を SQLite に保存する。

mod alert;
mod backup;
mod clock;
mod derive;
mod error;
mod migrate;
mod policy;
mod queue;
mod raw;
mod read;
mod snapshot;
mod user;

pub use alert::{AlertRow, AlertView};
pub use backup::{Exported, Imported};
pub use clock::jst_now;
pub use error::StoreError;
pub use parse::{BetType, RaceKey, Resource};
pub use queue::{Job, Priority, QueueCounts, Task};
pub use read::*;
pub use snapshot::{BackupState, DataSummary, RestorePlan, discard};

use jiff::civil::DateTime;
use parse::PARSER_VERSION;
use rusqlite::{Connection, TransactionBehavior};
use serde_json::Value;
use std::path::Path;

pub struct Store {
    conn: Connection,
}

/// 読めなかったときは負にする。版が同じうちは、作り直しても結果が変わらないため
fn parsed_by(ok: bool) -> i64 {
    if ok { PARSER_VERSION } else { -PARSER_VERSION }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Saved {
    /// 新しい内容を保存した
    New,
    /// 前回と同じ内容だった
    Unchanged,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rebuilt {
    pub replayed: usize,
    /// 解析できなかった原本(資源名と理由)。原本は残っている
    pub failed: Vec<(String, String)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Overview {
    pub schema_version: i64,
    pub raw_responses: i64,
    pub races: i64,
    pub players: i64,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::prepare(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self, StoreError> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut conn: Connection) -> Result<Self, StoreError> {
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;
             PRAGMA busy_timeout = 5000;",
        )?;
        // 画面と収集が別の接続で書く。読んでから書くと busy_timeout が効かずに失敗するので、最初に書き込み権を取る
        conn.set_transaction_behavior(TransactionBehavior::Immediate);
        migrate::run(&mut conn)?;
        read::add_functions(&conn)?;
        Ok(Self { conn })
    }

    /// 応答を保存し、表を更新する。`now` は日本時間。
    ///
    /// 解析に失敗しても原本は残す。パーサーを直してから `rebuild` すれば、取り直さずに済む。
    pub fn ingest(&mut self, resource: &Resource, body: &Value, now: DateTime) -> Result<Saved, StoreError> {
        let mut body = body.clone();
        if !self.keeps_predictions()? {
            parse::strip_predictions(&mut body);
        }
        let parsed = parse::parse(resource, &body);

        let tx = self.conn.transaction()?;
        let raw = raw::save(&tx, resource, &body, now)?;
        if let Ok(parsed) = &parsed {
            derive::write(&tx, resource, parsed, &raw.fetched_at, raw.id)?;
        }
        let blank = parsed.as_ref().is_ok_and(|p| p.is_blank());
        let version = parsed_by(parsed.is_ok());
        policy::record(&tx, resource, Some(raw.id), blank, version, now)?;
        tx.commit()?;

        parsed?;
        Ok(if raw.is_new { Saved::New } else { Saved::Unchanged })
    }

    /// API が「0件」と答えたことを記録する。前に取れた内容は消さない
    pub fn mark_empty(&mut self, resource: &Resource, now: DateTime) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        policy::record(&tx, resource, None, true, 0, now)?;
        tx.commit()?;
        Ok(())
    }

    /// 自動の収集で取りに行くべきか。手動の再取得では、これを見ずに取る
    pub fn should_fetch(&self, resource: &Resource, now: DateTime) -> Result<bool, StoreError> {
        policy::should_fetch(&self.conn, resource, now)
    }

    /// パーサーが新しくなり、表を作り直す必要があるか
    pub fn needs_rebuild(&self) -> Result<bool, StoreError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM resource_state WHERE raw_id IS NOT NULL AND ABS(parsed_by) <> ?1)",
            [PARSER_VERSION],
            |r| r.get(0),
        )?)
    }

    /// 派生の表をすべて消し、原本から作り直す。お気に入りとメモには触れない
    pub fn rebuild(&mut self) -> Result<Rebuilt, StoreError> {
        let tx = self.conn.transaction()?;
        derive::clear(&tx)?;
        let mut report = Rebuilt::default();
        {
            let mut stmt =
                tx.prepare("SELECT raw_id, resource, fetched_at, body_z FROM raw_responses ORDER BY raw_id")?;
            let mut rows = stmt.query([])?;
            while let Some(row) = rows.next()? {
                let raw_id: i64 = row.get(0)?;
                let name: String = row.get(1)?;
                let fetched_at: String = row.get(2)?;
                let resource: Resource = name.parse()?;
                let body = raw::unpack(&row.get::<_, Vec<u8>>(3)?)?;
                let parsed = parse::parse(&resource, &body);
                let version = parsed_by(parsed.is_ok());
                match parsed {
                    Ok(p) => {
                        derive::write(&tx, &resource, &p, &fetched_at, raw_id)?;
                        report.replayed += 1;
                    }
                    Err(e) => report.failed.push((name.clone(), e.to_string())),
                }
                tx.prepare_cached(
                    "UPDATE resource_state SET parsed_by = ?2 WHERE resource = ?1 AND raw_id = ?3",
                )?
                .execute((&name, version, raw_id))?;
            }
        }
        tx.commit()?;
        Ok(report)
    }

    /// 最後に取った原本
    pub fn latest_raw(&self, resource: &Resource) -> Result<Option<Value>, StoreError> {
        raw::latest(&self.conn, resource)
    }

    pub fn overview(&self) -> Result<Overview, StoreError> {
        Ok(self.conn.query_row(
            "SELECT (SELECT user_version FROM pragma_user_version),
                    (SELECT COUNT(*) FROM raw_responses),
                    (SELECT COUNT(*) FROM races),
                    (SELECT COUNT(*) FROM players)",
            [],
            |r| {
                Ok(Overview {
                    schema_version: r.get(0)?,
                    raw_responses: r.get(1)?,
                    races: r.get(2)?,
                    players: r.get(3)?,
                })
            },
        )?)
    }
}
