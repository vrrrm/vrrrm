use super::{PLAYER_MATCH, like_patterns};
use crate::{Store, StoreError};
use parse::{RaceKey, Resource};
use rusqlite::{OptionalExtension, Row, named_params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 集計に数える走。走っていない欠車(「欠責」など)と、不成立のレースは除く。
/// 公式の近10走の着順の数も、不成立のレースの走は、事故が付いていても数えていない
const COUNTED: &str = "(NOT voided AND (finish_order IS NOT NULL OR accident_name NOT LIKE '欠%'))";

/// 1人の走に、走路状態とハンデを付けて、条件で絞ったもの。
///
/// 走路状態は、発走時点の値だけを使う。発表時点のものは、発走までに変わることがある。発走時点の天候がまだなら、
/// 0 は「良」ではなく未発表かもしれないので、これも使わない
const RUNS: &str = "WITH every AS (
    SELECT v.*,
           COALESCE(
               (SELECT race_situation FROM races x WHERE x.race_id = v.race_id AND race_weather IS NOT NULL),
               (SELECT situation FROM past_runs p WHERE p.player_code = v.player_code AND p.race_id = v.race_id)
           ) AS track,
           (SELECT handicap_m FROM entries e WHERE e.race_id = v.race_id AND e.car_no = v.car_no) AS handicap
      FROM player_runs v
     WHERE v.player_code = :code
       AND (:from IS NULL OR v.race_id / 1000 >= CAST(REPLACE(:from, '-', '') AS INTEGER))
       AND (:to IS NULL OR v.race_id / 1000 <= CAST(REPLACE(:to, '-', '') AS INTEGER))
       AND (:place IS NULL OR v.race_id / 100 % 10 = :place)
), runs AS (
    SELECT * FROM every
     WHERE (:track IS NULL OR track = :track) AND (:handicap IS NULL OR handicap = :handicap)
)";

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
    /// 集めた出走表のうち、最も新しいもののランク。「S-28」の形
    pub rank: Option<String>,
}

/// 選手の一覧を絞る条件。空の項目は条件にしない
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts", optional_fields))]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerFilter {
    /// コード・名前・カナの一部
    pub query: String,
    pub favorites: bool,
    pub home_place: Option<i64>,
    /// `S`、`A`、`B` のどれか。指定すると、ランクの順に並べる
    pub rank: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PlayerPage {
    pub players: Vec<PlayerRow>,
    /// 条件に合う人数。`players` より多いことがある
    pub total: i64,
}

/// 成績と戦績に数える走を絞る条件。空の項目は条件にしない
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts", optional_fields))]
#[serde(rename_all = "camelCase", default)]
pub struct RunFilter {
    /// `2026-12-26` の形。両端の日も入れる
    pub from: Option<String>,
    pub to: Option<String>,
    pub place: Option<i64>,
    /// 発走したときの走路状態のコード
    pub track: Option<i64>,
    /// 出走表に付いてくる過去成績にはないので、指定すると集めたレースだけになる
    pub handicap: Option<i64>,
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
    /// 走ごとに競走タイムから試走タイムを引いた値の平均。両方ある走だけで数える
    pub avg_gap_ms: Option<f64>,
}

/// ハンデごとのレース運び。周回ごとの順位のあるレースだけで数える
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PaceStats {
    /// 出走表がなく、分からない走は `None` にまとめる
    pub handicap: Option<i64>,
    pub runs: i64,
    /// 1周目の終わりの順位の平均
    pub avg_first_rank: f64,
    /// 1周目の終わりからゴールまでに上げた順位の平均。ゴールした走だけで数える
    pub avg_gain: Option<f64>,
    /// 先頭で終えた周の数(ゴールは周に数えない)
    pub led_laps: i64,
    pub laps: i64,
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
    /// レースが不成立か。中止を含む
    pub voided: bool,
    pub car_no: Option<i64>,
    pub race_ms: Option<i64>,
    pub trial_ms: Option<i64>,
    pub st_ms: Option<i64>,
    /// 発走したときの走路状態のコード
    pub situation: Option<i64>,
    pub handicap_m: Option<i64>,
    /// レースごと収集してあり、画面で開けるか。偽なら、出走表に付いてきた過去成績
    pub collected: bool,
    /// 成績に数えたか。欠車と不成立は数えない
    pub counted: bool,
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
    pub pace: Vec<PaceStats>,
    pub history: History,
    /// 条件に合う走のうち、まだレースごと集めていないものの数
    pub uncollected: usize,
    /// 条件を付けないときの、この選手のハンデ
    pub handicaps: Vec<i64>,
    pub profile: Option<Profile>,
    pub memo: Option<String>,
}

/// 選手の一覧に載っていないお気に入りも、コードだけは出す
const ROWS: &str =
    "SELECT c.player_code, COALESCE(p.name, c.player_code), p.kana, p.home_place_code, p.graduation,
        COALESCE(p.retired, 0), f.player_code IS NOT NULL,
        (SELECT rank FROM entries e WHERE e.player_code = c.player_code AND rank IS NOT NULL
          ORDER BY race_id DESC LIMIT 1) AS latest_rank,
        COUNT(*) OVER ()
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
        rank: r.get(7)?,
    })
}

impl Store {
    pub fn players(&self, filter: &PlayerFilter, limit: usize) -> Result<PlayerPage, StoreError> {
        let (like, kana) = like_patterns(&filter.query);
        let mut stmt = self.conn.prepare_cached(&format!(
            "{ROWS} WHERE {PLAYER_MATCH} AND (NOT :favorites OR f.player_code IS NOT NULL)
                AND (:home IS NULL OR p.home_place_code = :home)
                AND (:rank IS NULL OR latest_rank LIKE :rank || '-%')
              ORDER BY IIF(:rank IS NULL, 0, CAST(SUBSTR(latest_rank, LENGTH(:rank) + 2) AS INTEGER)),
                       c.player_code LIMIT :limit"
        ))?;
        let mut total = 0;
        let params = named_params! {
            ":like": like, ":kana": kana, ":favorites": filter.favorites, ":home": filter.home_place,
            ":rank": filter.rank.as_deref().filter(|rank| !rank.is_empty()), ":limit": limit as i64,
        };
        let players = stmt
            .query_map(params, |r| {
                total = r.get(8)?;
                player_row(r)
            })?
            .collect::<Result<_, _>>()?;
        Ok(PlayerPage { players, total })
    }

    /// `rows` は、戦績を新しいほうから何走まで返すか。`None` ならすべて
    pub fn player(
        &self,
        code: &str,
        filter: &RunFilter,
        rows: Option<usize>,
    ) -> Result<Option<PlayerDetail>, StoreError> {
        let Some(player) = self.player_row(code)? else { return Ok(None) };
        Ok(Some(PlayerDetail {
            player,
            stats: self.player_stats(code, filter)?,
            by_place: self.stat_groups(code, filter, "race_id / 100 % 10", "COUNT(*) DESC, 1")?,
            by_car: self.stat_groups(code, filter, "car_no", "1")?,
            by_track: self.track_stats(code, filter)?,
            pace: self.pace_stats(code, filter)?,
            history: self.history(code, filter, rows)?,
            uncollected: self.uncollected(code, filter)?.len(),
            handicaps: self.handicaps(code)?,
            profile: self.profile(code)?,
            memo: self.player_memo(code)?,
        }))
    }

    pub(super) fn player_row(&self, code: &str) -> Result<Option<PlayerRow>, StoreError> {
        Ok(self
            .conn
            .prepare_cached(&format!("{ROWS} WHERE c.player_code = ?1"))?
            .query_row([code], player_row)
            .optional()?)
    }

    /// 集めたレースで付いたことのあるハンデ
    pub(super) fn handicaps(&self, code: &str) -> Result<Vec<i64>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT DISTINCT handicap_m FROM entries JOIN results USING (race_id, car_no)
              WHERE entries.player_code = ?1 AND handicap_m IS NOT NULL ORDER BY 1",
        )?;
        let rows = stmt.query_map([code], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 条件に合う走を読む。どの集計も戦績も、ここから選んだ同じ走を使う
    fn runs<T>(
        &self,
        code: &str,
        f: &RunFilter,
        select: &str,
        read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!("{RUNS} {select}"))?;
        // 日付の入力欄は、消すと空の文字になる
        let day = |d: &Option<String>| d.clone().filter(|d| !d.is_empty());
        let params = named_params! {
            ":code": code, ":from": day(&f.from), ":to": day(&f.to),
            ":place": f.place, ":track": f.track, ":handicap": f.handicap,
        };
        Ok(stmt.query_map(params, read)?.collect::<Result<_, _>>()?)
    }

    pub fn player_stats(&self, code: &str, filter: &RunFilter) -> Result<PlayerStats, StoreError> {
        let select = format!(
            "SELECT {TALLY}, COUNT(*) FILTER (WHERE accident_name IS NOT NULL), AVG(race_ms), AVG(st_ms)
               FROM runs WHERE {COUNTED}"
        );
        let rows = self.runs(code, filter, &select, |r| {
            Ok(PlayerStats {
                runs: r.get(0)?,
                first: r.get(1)?,
                top2: r.get(2)?,
                top3: r.get(3)?,
                accidents: r.get(4)?,
                avg_race_ms: r.get(5)?,
                avg_st_ms: r.get(6)?,
            })
        })?;
        Ok(rows.into_iter().next().unwrap_or_default())
    }

    fn stat_groups(
        &self,
        code: &str,
        filter: &RunFilter,
        key: &str,
        order: &str,
    ) -> Result<Vec<StatGroup>, StoreError> {
        let select = format!(
            "SELECT {key}, {TALLY} FROM runs WHERE {COUNTED} AND {key} IS NOT NULL GROUP BY 1 ORDER BY {order}"
        );
        self.runs(code, filter, &select, |r| {
            Ok(StatGroup {
                key: r.get(0)?,
                runs: r.get(1)?,
                first: r.get(2)?,
                top2: r.get(3)?,
                top3: r.get(4)?,
            })
        })
    }

    pub(super) fn track_stats(&self, code: &str, filter: &RunFilter) -> Result<Vec<TrackStats>, StoreError> {
        let select = format!(
            "SELECT track, {TALLY}, AVG(trial_ms), AVG(race_ms), AVG(st_ms), AVG(race_ms - trial_ms)
               FROM runs WHERE {COUNTED} GROUP BY track ORDER BY track IS NULL, track"
        );
        self.runs(code, filter, &select, |r| {
            Ok(TrackStats {
                situation: r.get(0)?,
                runs: r.get(1)?,
                first: r.get(2)?,
                top2: r.get(3)?,
                top3: r.get(4)?,
                avg_trial_ms: r.get(5)?,
                avg_race_ms: r.get(6)?,
                avg_st_ms: r.get(7)?,
                avg_gap_ms: r.get(8)?,
            })
        })
    }

    /// `lap_no` の最後は周ではなく、ゴール線の通過順
    pub(super) fn pace_stats(&self, code: &str, filter: &RunFilter) -> Result<Vec<PaceStats>, StoreError> {
        let select = format!(
            "SELECT handicap, COUNT(*), AVG(first), AVG(first - goal), SUM(led), SUM(laps) FROM (
                SELECT handicap,
                       MAX(l.rank) FILTER (WHERE l.lap_no = 1) AS first,
                       MAX(l.rank) FILTER (WHERE l.lap_no = goal_no) AS goal,
                       COUNT(*) FILTER (WHERE l.lap_no < goal_no AND l.rank = 1) AS led,
                       COUNT(*) FILTER (WHERE l.lap_no < goal_no) AS laps
                  FROM (SELECT *, (SELECT MAX(lap_no) FROM lap_positions g WHERE g.race_id = runs.race_id) AS goal_no
                          FROM runs WHERE {COUNTED})
                  JOIN lap_positions l USING (race_id, car_no)
                 GROUP BY race_id)
              WHERE first IS NOT NULL GROUP BY handicap ORDER BY handicap IS NULL, handicap"
        );
        self.runs(code, filter, &select, |r| {
            Ok(PaceStats {
                handicap: r.get(0)?,
                runs: r.get(1)?,
                avg_first_rank: r.get(2)?,
                avg_gain: r.get(3)?,
                led_laps: r.get(4)?,
                laps: r.get(5)?,
            })
        })
    }

    pub(super) fn history(
        &self,
        code: &str,
        filter: &RunFilter,
        limit: Option<usize>,
    ) -> Result<History, StoreError> {
        let mut total = 0;
        // SQLite では、負の数は「すべて」
        let limit = limit.map_or(-1, |n| i64::try_from(n).unwrap_or(-1));
        let select = format!(
            "SELECT race_id, finish_order, accident_name, car_no, race_ms, trial_ms, st_ms, source = 'result',
                    track, handicap, {COUNTED}, COUNT(*) OVER (), voided
               FROM runs ORDER BY race_id DESC LIMIT {limit}"
        );
        let rows = self.runs(code, filter, &select, |r| {
            total = r.get(11)?;
            Ok((
                r.get(0)?,
                HistoryRow {
                    place: 0,
                    date: String::new(),
                    race_no: 0,
                    finish_order: r.get(1)?,
                    accident_name: r.get(2)?,
                    voided: r.get(12)?,
                    car_no: r.get(3)?,
                    race_ms: r.get(4)?,
                    trial_ms: r.get(5)?,
                    st_ms: r.get(6)?,
                    collected: r.get(7)?,
                    situation: r.get(8)?,
                    handicap_m: r.get(9)?,
                    counted: r.get::<_, Option<bool>>(10)?.unwrap_or(false),
                },
            ))
        })?;
        let rows = rows
            .into_iter()
            .map(|(id, row)| {
                let race = RaceKey::from_id(id)?;
                Ok(HistoryRow {
                    place: race.place.into(),
                    date: race.date.to_string(),
                    race_no: race.race_no.into(),
                    ..row
                })
            })
            .collect::<Result<_, StoreError>>()?;
        Ok(History { rows, total })
    }

    /// 条件に合う走のうち、まだレースごと集めていないもの。新しい順。結果がもう出てこないと確かめたレースは除く
    pub fn uncollected(&self, code: &str, filter: &RunFilter) -> Result<Vec<RaceKey>, StoreError> {
        let select = "SELECT race_id FROM runs WHERE source = 'program' ORDER BY race_id DESC";
        let ids: Vec<i64> = self.runs(code, filter, select, |r| r.get(0))?;
        let mut checked = self.conn.prepare_cached(
            "SELECT EXISTS (SELECT 1 FROM resource_state WHERE resource = ?1 AND state IN ('final', 'gone'))",
        )?;
        let mut races = Vec::new();
        for id in ids {
            let race = RaceKey::from_id(id)?;
            if !checked.query_row([Resource::Result(race).to_string()], |r| r.get(0))? {
                races.push(race);
            }
        }
        Ok(races)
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
