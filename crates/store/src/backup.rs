//! メモとお気に入りの書き出しと取り込み。公式サイトから集めたデータは入れない。

use crate::{Store, StoreError, clock::stamp};
use jiff::civil::DateTime;
use parse::RaceKey;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};

const APP: &str = "vrrrm";
/// ファイルの形の版。項目を足したら上げる。古いアプリが、知らない項目を黙って捨てないようにするため
const FORMAT: i64 = 1;

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Backup {
    app: String,
    format: i64,
    exported_at: String,
    favorites: Vec<Favorite>,
    race_memos: Vec<RaceMemo>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Favorite {
    player: String,
    created_at: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RaceMemo {
    place: i64,
    date: String,
    race_no: i64,
    memo: String,
    updated_at: String,
}

/// 書き出した数
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exported {
    pub memos: usize,
    pub favorites: usize,
}

/// 取り込んだ数
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub memos_added: usize,
    /// ファイルのほうが新しかったので、置き換えたメモ
    pub memos_updated: usize,
    /// 同じか、手元のほうが新しかったので、そのままにしたメモ
    pub memos_kept: usize,
    pub favorites_added: usize,
    pub favorites_kept: usize,
}

/// 新しい版のファイルは形が違うかもしれないので、先に版だけを見る
fn read(text: &str) -> Result<Backup, StoreError> {
    let bad = |reason: String| StoreError::BadBackup(reason);
    let value: serde_json::Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|_| bad("JSON ではありません".to_owned()))?;
    if value["app"] != APP {
        return Err(bad("vrrrm で書き出したものではありません".to_owned()));
    }
    match value["format"].as_i64() {
        Some(FORMAT) => serde_json::from_value(value).map_err(|e| bad(e.to_string())),
        Some(found) if found > FORMAT => Err(StoreError::NewBackup),
        _ => Err(bad("形式の版が正しくありません".to_owned())),
    }
}

impl Store {
    /// 書き出すファイルの中身
    pub fn export_user_data(&self, now: DateTime) -> Result<(String, Exported), StoreError> {
        let mut stmt =
            self.conn.prepare("SELECT player_code, created_at FROM user_favorites ORDER BY player_code")?;
        let favorites = stmt
            .query_map([], |r| Ok(Favorite { player: r.get(0)?, created_at: r.get(1)? }))?
            .collect::<Result<Vec<_>, _>>()?;
        let mut stmt =
            self.conn.prepare("SELECT race_id, memo, updated_at FROM user_race_memos ORDER BY race_id")?;
        let race_memos = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
            .map(|row| {
                let (id, memo, updated_at): (i64, String, String) = row?;
                let race = RaceKey::from_id(id)?;
                Ok(RaceMemo {
                    place: race.place.into(),
                    date: race.date.to_string(),
                    race_no: race.race_no.into(),
                    memo,
                    updated_at,
                })
            })
            .collect::<Result<Vec<_>, StoreError>>()?;
        let count = Exported { memos: race_memos.len(), favorites: favorites.len() };
        let backup =
            Backup { app: APP.to_owned(), format: FORMAT, exported_at: stamp(now), favorites, race_memos };
        Ok((serde_json::to_string_pretty(&backup)?, count))
    }

    /// 書き出したファイルの中身を足す。手元にしかないものは消さない。1つでも読めなければ、何も変えない
    pub fn import_user_data(&mut self, text: &str) -> Result<Imported, StoreError> {
        let backup = read(text)?;
        let mut done = Imported::default();
        let tx = self.conn.transaction()?;
        for f in &backup.favorites {
            if f.player.is_empty() || !f.player.bytes().all(|b| b.is_ascii_alphanumeric()) {
                return Err(StoreError::BadBackup(format!("選手コードが正しくありません: {}", f.player)));
            }
            let added = tx.execute(
                "INSERT INTO user_favorites (player_code, created_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                (&f.player, read_stamp(&f.created_at)?),
            )?;
            done.favorites_added += added;
            done.favorites_kept += 1 - added;
        }
        for m in &backup.race_memos {
            let name = || format!("レースが正しくありません: {} {} {}R", m.place, m.date, m.race_no);
            let race = m.date.parse().ok().and_then(|date| RaceKey::new(m.place, date, m.race_no).ok());
            let race = race.ok_or_else(|| StoreError::BadBackup(name()))?;
            merge_memo(&tx, &race, m, &mut done)?;
        }
        tx.commit()?;
        Ok(done)
    }
}

/// 両方にあれば、新しいほうを残す
fn merge_memo(
    conn: &Connection,
    race: &RaceKey,
    m: &RaceMemo,
    done: &mut Imported,
) -> Result<(), StoreError> {
    let updated_at = read_stamp(&m.updated_at)?;
    let mine: Option<String> = conn
        .query_row("SELECT updated_at FROM user_race_memos WHERE race_id = ?1", [race.id()], |r| r.get(0))
        .optional()?;
    let count = match mine {
        None => &mut done.memos_added,
        Some(mine) if mine < updated_at => &mut done.memos_updated,
        Some(_) => {
            done.memos_kept += 1;
            return Ok(());
        }
    };
    *count += 1;
    conn.execute(
        "INSERT OR REPLACE INTO user_race_memos (race_id, memo, updated_at) VALUES (?1, ?2, ?3)",
        (race.id(), &m.memo, &updated_at),
    )?;
    Ok(())
}

/// 新しさを文字で比べられるように、形をそろえる
fn read_stamp(s: &str) -> Result<String, StoreError> {
    let time: DateTime =
        s.parse().map_err(|_| StoreError::BadBackup(format!("時刻が正しくありません: {s}")))?;
    Ok(stamp(time))
}
