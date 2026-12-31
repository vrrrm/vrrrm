//! 作り直せないデータ。`rebuild` の対象にしない。

use crate::{Store, StoreError, clock::stamp};
use jiff::civil::DateTime;
use parse::RaceKey;
use rusqlite::{OptionalExtension, ToSql};

const KEEP_PREDICTIONS: &str = "keep_predictions";
const CHECK_UPDATES: &str = "check_updates";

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
