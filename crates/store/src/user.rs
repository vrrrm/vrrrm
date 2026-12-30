//! 作り直せないデータ。`rebuild` の対象にしない。

use crate::{Store, StoreError, clock::stamp};
use jiff::civil::DateTime;
use parse::RaceKey;
use rusqlite::OptionalExtension;

const KEEP_PREDICTIONS: &str = "keep_predictions";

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
        if memo.trim().is_empty() {
            self.conn.execute("DELETE FROM user_race_memos WHERE race_id = ?1", [race.id()])?;
        } else {
            self.conn.execute(
                "INSERT INTO user_race_memos (race_id, memo, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT (race_id) DO UPDATE SET memo = excluded.memo, updated_at = excluded.updated_at",
                (race.id(), memo, stamp(now)),
            )?;
        }
        Ok(())
    }

    pub fn memo(&self, race: &RaceKey) -> Result<Option<String>, StoreError> {
        Ok(self
            .conn
            .query_row("SELECT memo FROM user_race_memos WHERE race_id = ?1", [race.id()], |r| r.get(0))
            .optional()?)
    }

    /// 公式の予想とコメントを保存するか。初期値は保存しない
    pub fn keeps_predictions(&self) -> Result<bool, StoreError> {
        Ok(self.setting(KEEP_PREDICTIONS)?.as_deref() == Some("1"))
    }

    pub fn set_keeps_predictions(&self, keep: bool) -> Result<(), StoreError> {
        self.set_setting(KEEP_PREDICTIONS, Some(if keep { "1" } else { "0" }))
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
