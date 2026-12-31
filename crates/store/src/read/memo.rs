use crate::{Store, StoreError};
use parse::RaceKey;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RaceMemoRow {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub race_name: Option<String>,
    pub memo: String,
    pub updated_at: String,
    /// 画面で開けるか。別の PC から取り込んだメモは、レースがまだ手元にないことがある
    pub collected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PlayerMemoRow {
    pub code: String,
    pub name: String,
    pub memo: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct MemoPage {
    /// 新しいレースから
    pub races: Vec<RaceMemoRow>,
    /// 最近書いたものから
    pub players: Vec<PlayerMemoRow>,
}

impl Store {
    /// 空白で区切った言葉が、すべて入っているメモ。言葉がなければ全部。人が書いた数しかないので、件数は限らない
    pub fn memos(&self, words: &str) -> Result<MemoPage, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT m.race_id, r.race_name, m.memo, m.updated_at, r.race_id IS NOT NULL
               FROM user_race_memos m LEFT JOIN races r USING (race_id)
              WHERE has_words(m.memo, ?1) ORDER BY m.race_id DESC",
        )?;
        let mut rows = stmt.query([words])?;
        let mut races = Vec::new();
        while let Some(r) = rows.next()? {
            let race = RaceKey::from_id(r.get(0)?)?;
            races.push(RaceMemoRow {
                place: race.place.into(),
                date: race.date.to_string(),
                race_no: race.race_no.into(),
                race_name: r.get(1)?,
                memo: r.get(2)?,
                updated_at: r.get(3)?,
                collected: r.get(4)?,
            });
        }
        let players = self
            .conn
            .prepare_cached(
                "SELECT m.player_code, COALESCE(p.name, m.player_code), m.memo, m.updated_at
                   FROM user_player_memos m LEFT JOIN players p USING (player_code)
                  WHERE has_words(m.memo, ?1) ORDER BY m.updated_at DESC, m.player_code",
            )?
            .query_map([words], |r| {
                Ok(PlayerMemoRow { code: r.get(0)?, name: r.get(1)?, memo: r.get(2)?, updated_at: r.get(3)? })
            })?
            .collect::<Result<_, _>>()?;
        Ok(MemoPage { races, players })
    }
}
