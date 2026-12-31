use super::{PLAYER_MATCH, like_patterns};
use crate::{Store, StoreError};
use parse::{RaceKey, Resource};
use rusqlite::{OptionalExtension, Row, named_params};
use serde::Serialize;
use serde_json::Value;

/// 選手の画面に出す、最近の戦績の数
const HISTORY: i64 = 50;

/// 集計に数える走。走っていない欠車(「欠責」など)と、不成立のレース(着順も事故もない)は除く
const COUNTED: &str = "(finish_order IS NOT NULL OR accident_name NOT LIKE '欠%')";

const TALLY: &str = "COUNT(*),
    COUNT(*) FILTER (WHERE finish_order = 1),
    COUNT(*) FILTER (WHERE finish_order <= 2),
    COUNT(*) FILTER (WHERE finish_order <= 3)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PlayerRow {
    pub code: String,
    pub name: String,
    pub kana: Option<String>,
    pub home_place: Option<i64>,
    pub graduation: Option<String>,
    pub retired: bool,
    pub favorite: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PlayerPage {
    pub players: Vec<PlayerRow>,
    /// 条件に合う人数。`players` より多いことがある
    pub total: i64,
}

/// 収集した結果と、出走表に付いてきた過去成績を合わせた集計
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PlayerStats {
    pub runs: i64,
    pub first: i64,
    pub top2: i64,
    pub top3: i64,
    pub accidents: i64,
    pub avg_race_ms: Option<f64>,
    pub avg_st_ms: Option<f64>,
}

/// 場または車番ごとの集計
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct StatGroup {
    pub key: i64,
    pub runs: i64,
    pub first: i64,
    pub top2: i64,
    pub top3: i64,
}

/// 発走したときの走路状態ごとの集計
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TrackStats {
    /// API のコード。分からない走は `None` にまとめる
    pub situation: Option<i64>,
    pub runs: i64,
    pub first: i64,
    pub top2: i64,
    pub top3: i64,
    pub avg_trial_ms: Option<f64>,
    pub avg_race_ms: Option<f64>,
    pub avg_st_ms: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct HistoryRow {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub finish_order: Option<i64>,
    pub accident_name: Option<String>,
    pub car_no: Option<i64>,
    pub race_ms: Option<i64>,
    pub trial_ms: Option<i64>,
    pub st_ms: Option<i64>,
    /// レースごと収集してあり、画面で開けるか。偽なら、出走表に付いてきた過去成績
    pub collected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct History {
    /// 新しい順
    pub rows: Vec<HistoryRow>,
    pub total: i64,
}

/// 公式のプロフィール。形が決まっていないので、画面で読める項目だけを拾う
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Profile {
    pub checked_at: String,
    #[cfg_attr(test, ts(type = "unknown"))]
    pub body: Value,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PlayerDetail {
    pub player: PlayerRow,
    pub stats: PlayerStats,
    pub by_place: Vec<StatGroup>,
    /// 車番は出走表に付いてくる過去成績にはないので、収集した結果だけで数える
    pub by_car: Vec<StatGroup>,
    pub by_track: Vec<TrackStats>,
    pub history: History,
    pub profile: Option<Profile>,
    pub memo: Option<String>,
}

/// 選手の一覧に載っていないお気に入りも、コードだけは出す
const ROWS: &str =
    "SELECT c.player_code, COALESCE(p.name, c.player_code), p.kana, p.home_place_code, p.graduation,
        COALESCE(p.retired, 0), f.player_code IS NOT NULL, COUNT(*) OVER ()
   FROM (SELECT player_code FROM players UNION SELECT player_code FROM user_favorites) c
   LEFT JOIN players p USING (player_code)
   LEFT JOIN user_favorites f USING (player_code)";

fn player_row(r: &Row<'_>) -> rusqlite::Result<PlayerRow> {
    Ok(PlayerRow {
        code: r.get(0)?,
        name: r.get(1)?,
        kana: r.get(2)?,
        home_place: r.get(3)?,
        graduation: r.get(4)?,
        retired: r.get(5)?,
        favorite: r.get(6)?,
    })
}

impl Store {
    /// コード・名前・カナの一部で探す。空なら全員
    pub fn players(&self, query: &str, favorites: bool, limit: usize) -> Result<PlayerPage, StoreError> {
        let (like, kana) = like_patterns(query);
        let mut stmt = self.conn.prepare_cached(&format!(
            "{ROWS} WHERE {PLAYER_MATCH} AND (NOT :favorites OR f.player_code IS NOT NULL)
              ORDER BY c.player_code LIMIT :limit"
        ))?;
        let mut total = 0;
        let params =
            named_params! { ":like": like, ":kana": kana, ":favorites": favorites, ":limit": limit as i64 };
        let players = stmt
            .query_map(params, |r| {
                total = r.get(7)?;
                player_row(r)
            })?
            .collect::<Result<_, _>>()?;
        Ok(PlayerPage { players, total })
    }

    pub fn player(&self, code: &str) -> Result<Option<PlayerDetail>, StoreError> {
        let player = self
            .conn
            .prepare_cached(&format!("{ROWS} WHERE c.player_code = ?1"))?
            .query_row([code], player_row)
            .optional()?;
        let Some(player) = player else { return Ok(None) };
        Ok(Some(PlayerDetail {
            player,
            stats: self.player_stats(code)?,
            by_place: self.stat_groups(code, "race_id / 100 % 10", "COUNT(*) DESC, 1")?,
            by_car: self.stat_groups(code, "car_no", "1")?,
            by_track: self.track_stats(code)?,
            history: self.history(code)?,
            profile: self.profile(code)?,
            memo: self.player_memo(code)?,
        }))
    }

    pub fn player_stats(&self, code: &str) -> Result<PlayerStats, StoreError> {
        Ok(self
            .conn
            .prepare_cached(&format!(
                "SELECT {TALLY}, COUNT(*) FILTER (WHERE accident_name IS NOT NULL), AVG(race_ms), AVG(st_ms)
                   FROM player_runs WHERE player_code = ?1 AND {COUNTED}"
            ))?
            .query_row([code], |r| {
                Ok(PlayerStats {
                    runs: r.get(0)?,
                    first: r.get(1)?,
                    top2: r.get(2)?,
                    top3: r.get(3)?,
                    accidents: r.get(4)?,
                    avg_race_ms: r.get(5)?,
                    avg_st_ms: r.get(6)?,
                })
            })?)
    }

    fn stat_groups(&self, code: &str, key: &str, order: &str) -> Result<Vec<StatGroup>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {key}, {TALLY} FROM player_runs
              WHERE player_code = ?1 AND {COUNTED} AND {key} IS NOT NULL GROUP BY 1 ORDER BY {order}"
        ))?;
        let rows = stmt.query_map([code], |r| {
            Ok(StatGroup {
                key: r.get(0)?,
                runs: r.get(1)?,
                first: r.get(2)?,
                top2: r.get(3)?,
                top3: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 発表時点の走路状態は、発走までに変わることがあるので使わない。発走時点の天候がまだなら、走路状態の 0 は
    /// 「良」ではなく未発表かもしれないので、これも使わない
    fn track_stats(&self, code: &str) -> Result<Vec<TrackStats>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT COALESCE(
                        (SELECT race_situation FROM races x WHERE x.race_id = r.race_id AND race_weather IS NOT NULL),
                        (SELECT situation FROM past_runs p WHERE p.player_code = r.player_code AND p.race_id = r.race_id)
                    ) AS track, {TALLY}, AVG(trial_ms), AVG(race_ms), AVG(st_ms)
               FROM player_runs r WHERE player_code = ?1 AND {COUNTED}
              GROUP BY track ORDER BY track IS NULL, track"
        ))?;
        let rows = stmt.query_map([code], |r| {
            Ok(TrackStats {
                situation: r.get(0)?,
                runs: r.get(1)?,
                first: r.get(2)?,
                top2: r.get(3)?,
                top3: r.get(4)?,
                avg_trial_ms: r.get(5)?,
                avg_race_ms: r.get(6)?,
                avg_st_ms: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn history(&self, code: &str) -> Result<History, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT race_id, finish_order, accident_name, car_no, race_ms, trial_ms, st_ms, source = 'result',
                    COUNT(*) OVER ()
               FROM player_runs WHERE player_code = ?1 ORDER BY race_id DESC LIMIT ?2",
        )?;
        let mut rows = stmt.query((code, HISTORY))?;
        let mut history = History { rows: Vec::new(), total: 0 };
        while let Some(r) = rows.next()? {
            let race = RaceKey::from_id(r.get(0)?)?;
            history.total = r.get(8)?;
            history.rows.push(HistoryRow {
                place: race.place.into(),
                date: race.date.to_string(),
                race_no: race.race_no.into(),
                finish_order: r.get(1)?,
                accident_name: r.get(2)?,
                car_no: r.get(3)?,
                race_ms: r.get(4)?,
                trial_ms: r.get(5)?,
                st_ms: r.get(6)?,
                collected: r.get(7)?,
            });
        }
        Ok(history)
    }

    fn profile(&self, code: &str) -> Result<Option<Profile>, StoreError> {
        let resource = Resource::Profile(code.to_owned());
        let Some(body) = self.latest_raw(&resource)? else { return Ok(None) };
        let checked_at = self.conn.query_row(
            "SELECT checked_at FROM resource_state WHERE resource = ?1",
            [resource.to_string()],
            |r| r.get(0),
        )?;
        Ok(Some(Profile { checked_at, body }))
    }
}
