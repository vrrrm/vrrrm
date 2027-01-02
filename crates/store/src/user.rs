//! 作り直せないデータ。`rebuild` の対象にしない。

use crate::{Store, StoreError, clock::stamp};
use jiff::civil::DateTime;
use parse::RaceKey;
use rusqlite::{OptionalExtension, ToSql};
use serde::Serialize;

const KEEP_PREDICTIONS: &str = "keep_predictions";
const CHECK_UPDATES: &str = "check_updates";
/// 画面に合わせて選ぶものなので、控えから戻しても変えない
pub(crate) const TEXT_SIZE: &str = "text_size";

/// 選べる文字の大きさ。初めの大きさに対する % で、小さい順
const TEXT_SIZES: [i64; 7] = [80, 90, 100, 110, 125, 150, 175];
const NORMAL_SIZE: i64 = 100;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TextSize {
    /// 初めの大きさに対する %
    pub percent: i64,
    /// 選べる大きさ。小さい順
    pub choices: Vec<i64>,
}

impl Store {
    pub fn set_favorite(&self, player_code: &str, on: bool, now: DateTime) -> Result<(), StoreError> {
        if on {
            self.conn.execute(
                "INSERT INTO user_favorites (player_code, created_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                (player_code, stamp(now)),
            )?;
        } else {
            self.conn.execute("DELETE FROM user_favorites WHERE player_code = ?1", [player_code])?;
        }
        Ok(())
    }

    pub fn favorites(&self) -> Result<Vec<String>, StoreError> {
        let mut stmt = self.conn.prepare("SELECT player_code FROM user_favorites ORDER BY player_code")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 空白だけのメモは削除として扱う
    pub fn set_memo(&self, race: &RaceKey, memo: &str, now: DateTime) -> Result<(), StoreError> {
        self.write_memo("user_race_memos", "race_id", race.id(), memo, now)
    }

    pub fn memo(&self, race: &RaceKey) -> Result<Option<String>, StoreError> {
        self.read_memo("user_race_memos", "race_id", race.id())
    }

    /// 空白だけのメモは削除として扱う
    pub fn set_player_memo(&self, player_code: &str, memo: &str, now: DateTime) -> Result<(), StoreError> {
        self.write_memo("user_player_memos", "player_code", player_code, memo, now)
    }

    pub fn player_memo(&self, player_code: &str) -> Result<Option<String>, StoreError> {
        self.read_memo("user_player_memos", "player_code", player_code)
    }

    fn write_memo(
        &self,
        table: &str,
        key: &str,
        id: impl ToSql,
        memo: &str,
        now: DateTime,
    ) -> Result<(), StoreError> {
        if memo.trim().is_empty() {
            self.conn.execute(&format!("DELETE FROM {table} WHERE {key} = ?1"), [id])?;
        } else {
            self.conn.execute(
                &format!("INSERT OR REPLACE INTO {table} ({key}, memo, updated_at) VALUES (?1, ?2, ?3)"),
                (id, memo, stamp(now)),
            )?;
        }
        Ok(())
    }

    fn read_memo(&self, table: &str, key: &str, id: impl ToSql) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row(&format!("SELECT memo FROM {table} WHERE {key} = ?1"), [id], |r| r.get(0))
            .optional()?)
    }

    /// 公式の予想とコメントを保存するか。初期値は保存しない
    pub fn keeps_predictions(&self) -> Result<bool, StoreError> {
        Ok(self.setting(KEEP_PREDICTIONS)?.as_deref() == Some("1"))
    }

    pub fn set_keeps_predictions(&self, keep: bool) -> Result<(), StoreError> {
        self.set_setting(KEEP_PREDICTIONS, Some(if keep { "1" } else { "0" }))
    }

    /// アプリを開いたときに、新しい版を確かめるか。初期値は確かめる
    pub fn checks_updates(&self) -> Result<bool, StoreError> {
        Ok(self.setting(CHECK_UPDATES)?.as_deref() != Some("0"))
    }

    pub fn set_checks_updates(&self, check: bool) -> Result<(), StoreError> {
        self.set_setting(CHECK_UPDATES, Some(if check { "1" } else { "0" }))
    }

    /// 画面全体の、文字の大きさ
    pub fn text_size(&self) -> Result<TextSize, StoreError> {
        let saved = self.setting(TEXT_SIZE)?.and_then(|v| v.parse().ok());
        let percent = saved.filter(|p| TEXT_SIZES.contains(p)).unwrap_or(NORMAL_SIZE);
        Ok(TextSize { percent, choices: TEXT_SIZES.to_vec() })
    }

    /// 選べない大きさなら、変えずに偽を返す
    pub fn set_text_size(&self, percent: i64) -> Result<bool, StoreError> {
        let known = TEXT_SIZES.contains(&percent);
        if known {
            self.set_setting(TEXT_SIZE, Some(&percent.to_string()))?;
        }
        Ok(known)
    }

    pub(crate) fn setting(&self, key: &str) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0))
            .optional()?)
    }

    /// `None` なら消す
    pub(crate) fn set_setting(&self, key: &str, value: Option<&str>) -> Result<(), StoreError> {
        match value {
            Some(value) => self.conn.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (key, value),
            )?,
            None => self.conn.execute("DELETE FROM settings WHERE key = ?1", [key])?,
        };
        Ok(())
    }
}
