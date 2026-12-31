use super::cut;
use crate::{Store, StoreError, policy};
use jiff::civil::{Date, DateTime};
use parse::Resource;
use rusqlite::{OptionalExtension, Row, named_params};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DayKey {
    pub place: i64,
    pub date: String,
}

/// 1場の1開催日
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DayRow {
    pub place: i64,
    pub date: String,
    pub title: Option<String>,
    pub grade_name: Option<String>,
    pub nighter_name: Option<String>,
    pub day_no: Option<i64>,
    pub final_race_no: Option<i64>,
    /// 出走表か結果のあるレースの数
    pub races: i64,
    /// 結果のあるレースの数
    pub results: i64,
    pub first_start: Option<String>,
    /// 締切後のオッズがあるか、公式サイトにもうないと確かめたレースの数。`final_race_no` より少なければ、欠けている
    pub odds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DayPage {
    pub days: Vec<DayRow>,
    pub has_more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RaceTab {
    pub race_no: i64,
    pub race_name: Option<String>,
    pub start_time: Option<String>,
    pub has_result: bool,
    pub has_memo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DayDetail {
    pub day: DayRow,
    pub races: Vec<RaceTab>,
    /// 日付順で前と後の開催日(ほかの場も含む)
    pub prev: Option<DayKey>,
    pub next: Option<DayKey>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LiveMeeting {
    pub day: DayRow,
    pub race_no: Option<i64>,
    pub race_name: Option<String>,
    pub distance_m: Option<i64>,
    pub race_start_time: Option<String>,
    pub live_start_time: Option<String>,
    pub live_end_time: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TodayView {
    pub date: String,
    /// 今日の開催を公式サイトで確かめた時刻。まだなら `None`
    pub checked_at: Option<String>,
    pub meetings: Vec<LiveMeeting>,
}

/// 開催の一覧にある日と、レースだけ取れている日の両方
const ALL_DAYS: &str = "(SELECT place_code, race_date FROM race_days
                         UNION SELECT place_code, race_date FROM races)";

const DAY_COLUMNS: &str =
    "d.place_code, d.race_date, m.title, m.grade_name, m.nighter_name, rd.day_no, rd.final_race_no,
    (SELECT COUNT(*) FROM races r WHERE r.place_code = d.place_code AND r.race_date = d.race_date
        AND (EXISTS (SELECT 1 FROM entries e WHERE e.race_id = r.race_id)
             OR EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id))),
    (SELECT COUNT(*) FROM races r WHERE r.place_code = d.place_code AND r.race_date = d.race_date
        AND EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id)),
    (SELECT MIN(start_time) FROM races r WHERE r.place_code = d.place_code AND r.race_date = d.race_date),
    (SELECT COUNT(*) FROM resource_state s
       LEFT JOIN raw_responses w USING (raw_id)
       LEFT JOIN races r ON r.place_code = d.place_code AND r.race_date = d.race_date
            AND s.resource = 'odds/' || r.place_code || '/' || r.race_date || '/' || r.race_no
      -- 1日分だけを、主キーの範囲で探す('0' は '/' の次の文字)
      WHERE s.resource > 'odds/' || d.place_code || '/' || d.race_date || '/'
        AND s.resource < 'odds/' || d.place_code || '/' || d.race_date || '0'
        AND (s.state IN ('final', 'gone')
             -- 締切の前に取ったきりのものは、最後のオッズがまだない。締切が分からなければ、その日の終わりとみなす
             OR s.state = 'provisional'
                AND w.last_seen_at >= d.race_date || 'T' || COALESCE(r.vote_close_time, r.start_time, '24:00')))";

const DAY_JOINS: &str =
    "LEFT JOIN race_days rd ON rd.place_code = d.place_code AND rd.race_date = d.race_date
    LEFT JOIN meetings m ON m.meeting_id = rd.meeting_id";

fn day_row(r: &Row<'_>) -> rusqlite::Result<DayRow> {
    Ok(DayRow {
        place: r.get(0)?,
        date: r.get(1)?,
        title: r.get(2)?,
        grade_name: r.get(3)?,
        nighter_name: r.get(4)?,
        day_no: r.get(5)?,
        final_race_no: r.get(6)?,
        races: r.get(7)?,
        results: r.get(8)?,
        first_start: r.get(9)?,
        odds: r.get(10)?,
    })
}

impl Store {
    /// 開催日の一覧。新しい順
    pub fn days(&self, place: Option<i64>, limit: usize) -> Result<DayPage, StoreError> {
        // 数を数えるのは、表示する行だけにする
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {DAY_COLUMNS}
               FROM (SELECT * FROM {ALL_DAYS} WHERE :place IS NULL OR place_code = :place
                      ORDER BY race_date DESC, place_code LIMIT :limit) d {DAY_JOINS}
              ORDER BY d.race_date DESC, d.place_code"
        ))?;
        let rows = stmt
            .query_map(named_params! { ":place": place, ":limit": limit as i64 + 1 }, day_row)?
            .collect::<Result<_, _>>()?;
        let (days, has_more) = cut(rows, limit);
        Ok(DayPage { days, has_more })
    }

    /// 集めた日のうち、オッズが欠けていて、まだ公式サイトから取れるはずの日。先に取れなくなる、古い日から
    pub fn odds_gaps(&self, place: Option<i64>, now: DateTime) -> Result<Vec<DayRow>, StoreError> {
        let (from, before) = policy::odds_still_available(now);
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {DAY_COLUMNS}
               FROM (SELECT * FROM {ALL_DAYS} WHERE (:place IS NULL OR place_code = :place)
                        AND race_date >= :from AND race_date < :before) d {DAY_JOINS}
              ORDER BY d.race_date, d.place_code"
        ))?;
        let params =
            named_params! { ":place": place, ":from": from.to_string(), ":before": before.to_string() };
        let mut days = stmt.query_map(params, day_row)?.collect::<Result<Vec<_>, _>>()?;
        days.retain(|d| d.races > 0 && d.odds < d.final_race_no.unwrap_or(d.races));
        Ok(days)
    }

    pub fn day(&self, place: i64, date: Date) -> Result<Option<DayDetail>, StoreError> {
        let date = date.to_string();
        let day = self
            .conn
            .prepare_cached(&format!(
                "SELECT {DAY_COLUMNS} FROM {ALL_DAYS} d {DAY_JOINS} WHERE d.place_code = ?1 AND d.race_date = ?2"
            ))?
            .query_row((place, &date), day_row)
            .optional()?;
        let Some(day) = day else { return Ok(None) };
        let races = self
            .conn
            .prepare_cached(
                "SELECT race_no, race_name, start_time,
                        EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id),
                        EXISTS (SELECT 1 FROM user_race_memos m WHERE m.race_id = r.race_id)
                   FROM races r WHERE place_code = ?1 AND race_date = ?2 ORDER BY race_no",
            )?
            .query_map((place, &date), |r| {
                Ok(RaceTab {
                    race_no: r.get(0)?,
                    race_name: r.get(1)?,
                    start_time: r.get(2)?,
                    has_result: r.get(3)?,
                    has_memo: r.get(4)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let neighbour = |compare: &str, order: &str| {
            self.conn
                .prepare_cached(&format!(
                    "SELECT place_code, race_date FROM {ALL_DAYS}
                      WHERE (race_date, place_code) {compare} (?2, ?1)
                      ORDER BY race_date {order}, place_code {order} LIMIT 1"
                ))?
                .query_row((place, &date), |r| Ok(DayKey { place: r.get(0)?, date: r.get(1)? }))
                .optional()
        };
        let (prev, next) = (neighbour("<", "DESC")?, neighbour(">", "ASC")?);
        Ok(Some(DayDetail { day, races, prev, next }))
    }

    /// 本日の開催。保存してあるものだけを見る
    pub fn today(&self, today: Date) -> Result<TodayView, StoreError> {
        let date = today.to_string();
        let checked_at: Option<String> = self
            .conn
            .query_row(
                "SELECT checked_at FROM resource_state WHERE resource = ?1 AND substr(checked_at, 1, 10) = ?2",
                (Resource::HoldToday.to_string(), &date),
                |r| r.get(0),
            )
            .optional()?;
        // 前の日の応答に入っている時刻は使わない
        let live = match checked_at {
            Some(_) => {
                self.latest_raw(&Resource::HoldToday)?.map(|b| parse::live_info(&b)).unwrap_or_default()
            }
            None => Vec::new(),
        };
        let meetings = self
            .conn
            .prepare_cached(&format!(
                "SELECT {DAY_COLUMNS} FROM {ALL_DAYS} d {DAY_JOINS} WHERE d.race_date = ?1 ORDER BY d.place_code"
            ))?
            .query_map([&date], day_row)?
            .map(|day| {
                let day = day?;
                let live = live.iter().find(|l| l.place_code == day.place).cloned();
                Ok(LiveMeeting {
                    race_no: live.as_ref().and_then(|l| l.race_no),
                    race_name: live.as_ref().and_then(|l| l.race_name.clone()),
                    distance_m: live.as_ref().and_then(|l| l.distance_m),
                    race_start_time: live.as_ref().and_then(|l| l.race_start_time.clone()),
                    live_start_time: live.as_ref().and_then(|l| l.live_start_time.clone()),
                    live_end_time: live.and_then(|l| l.live_end_time),
                    day,
                })
            })
            .collect::<rusqlite::Result<_>>()?;
        Ok(TodayView { date, checked_at, meetings })
    }
}
