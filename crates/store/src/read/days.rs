use super::line::RaceLine;
use super::race::ABSENT;
use super::times::{NextRace, moment, next_race};
use crate::clock::stamp;
use crate::policy::{self, DEFAULT_WATCH, PARTIAL_RESULT, WATCH_CHOICES};
use crate::{Store, StoreError};
use jiff::{
    ToSpan,
    civil::{Date, DateTime},
};
use parse::{BetType, ComingMeeting, RaceKey, Resource};
use rusqlite::{OptionalExtension, Row, named_params};
use serde::Serialize;
use serde_json::Value;
use std::collections::{BTreeSet, HashSet};

const GAP_DAYS: &str = "gap_days";
/// `GAP_DAYS` が、見つかったすべてのとき
const ALL_GAPS: &str = "all";
const GAPS_OPEN: &str = "gaps_open";
/// 本日の開催の画面に出す、集めてある開催の数。5場なら、1日か2日分
const RECENT_DAYS: i64 = 5;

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
    /// 結果のそろったレースの数。途中の結果は数えない
    pub results: i64,
    /// 結果がもう出てこないと確かめたレースの数
    pub no_result: i64,
    pub first_start: Option<String>,
    /// 締切後のオッズがあるか、公式サイトにもうないと確かめたレースの数。`final_race_no` より少なければ、欠けている
    pub odds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DayMonth {
    /// "2026-12" の形
    pub month: String,
    /// 開催日の数。同じ日に2場であれば2
    pub count: usize,
    /// 開催のあった日。新しい順
    pub dates: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DayDetail {
    pub day: DayRow,
    /// 番号の順。払戻は3連単だけ
    pub races: Vec<RaceLine>,
    /// 日付順で前と後の開催日(ほかの場も含む)
    pub prev: Option<DayKey>,
    pub next: Option<DayKey>,
    /// どの節の日かが分かり、節のまとめを出せるか
    pub in_meeting: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LiveMeeting {
    pub day: DayRow,
    /// 次に発走するレース。発走が終わったか、時刻が分からなければ `None`
    pub next: Option<NextRace>,
    /// 最終レースの発走時刻を過ぎた
    pub finished: bool,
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
    /// 今日と明日、お気に入りの選手が乗るレース。発走の順。お気に入りがなければ `None`
    pub favorites: Option<Vec<FavoriteRun>>,
    /// 明日の開催。確かめたのが今日でなければ空
    pub tomorrow: Vec<ComingRow>,
    /// 明後日より後に始まる、各場の次の開催
    pub next: Vec<ComingRow>,
    /// 集めてある開催のうち、昨日までの新しいもの。新しい順
    pub recent: Vec<DayRow>,
}

/// お気に入りの選手の1走。出走表を集めてある分だけ
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct FavoriteRun {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub race_name: Option<String>,
    pub start_time: Option<String>,
    /// 投票締切の日時。締切前に知らせられるかが分かる
    pub close_at: Option<String>,
    pub car_no: i64,
    pub player_code: String,
    pub player_name: String,
    pub handicap_m: Option<i64>,
    pub absent: bool,
    pub has_result: bool,
    pub finish_order: Option<i64>,
    pub accident_name: Option<String>,
    /// レースが不成立か。中止を含む
    pub voided: bool,
}

/// これからの開催
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ComingRow {
    pub place: i64,
    pub period_start: String,
    pub period_end: Option<String>,
    pub day_no: Option<i64>,
    pub title: Option<String>,
    pub grade_name: Option<String>,
    pub live_start_time: Option<String>,
    pub live_end_time: Option<String>,
}

fn coming_row(c: ComingMeeting) -> ComingRow {
    ComingRow {
        place: c.meeting.place_code,
        period_start: c.meeting.period_start.to_string(),
        period_end: c.meeting.period_end.map(|d| d.to_string()),
        day_no: c.day_no,
        title: c.meeting.title,
        grade_name: c.meeting.grade_name,
        live_start_time: c.live_start_time,
        live_end_time: c.live_end_time,
    }
}

/// オッズの足りない日の一覧
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsGaps {
    /// 何日前までを並べたか。`None` なら、見つかったすべて
    pub within: Option<i64>,
    /// `within` に選べる日数。ほかに、すべても選べる
    pub choices: Vec<i64>,
    /// 古い順
    pub days: Vec<DayRow>,
    /// 並べた範囲より前にある、オッズの足りない日の数
    pub older: usize,
    /// 画面で、日の並びまで出しておくか。畳んでいれば、日の数だけを出す
    pub open: bool,
}

/// 期間を集めると、何件送ることになるか
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CollectPlan {
    /// 開催があったと分かっていて、集めるものが残っている日の数。同じ日に2場であれば2
    pub days: i64,
    /// その日の分で送る件数。最終レースが分からなければ 12 レースとみなすので、多めになる
    pub requests: i64,
    /// 開催があったかどうかが分からない日の数。1件送って確かめ、開催があれば、その日の分も送る
    pub unknown: i64,
}

/// 開催の一覧にある日と、レースだけ取れている日の両方
const ALL_DAYS: &str = "(SELECT place_code, race_date FROM race_days
                         UNION SELECT place_code, race_date FROM races)";

/// 集めた出走表に付いていた過去成績にある日。`:first` から `:end` の手前までの `race_id` を見る。
/// 一覧にもない、集め忘れた日が見つかる
pub(super) const PAST_DAYS: &str = "SELECT race_id / 100 % 10 AS place_code,
           printf('%04d-%02d-%02d', race_id / 10000000, race_id / 100000 % 100, race_id / 1000 % 100) AS race_date
      FROM past_runs WHERE race_id >= :first AND race_id < :end";

/// その日の、どのレースの `race_id` よりも小さい数
pub(super) fn day_start(date: Date) -> i64 {
    (i64::from(date.year()) * 10_000 + i64::from(date.month()) * 100 + i64::from(date.day())) * 1000
}

pub(super) fn day_columns() -> String {
    format!(
        "d.place_code, d.race_date, m.title, m.grade_name, m.nighter_name, rd.day_no, rd.final_race_no,
    (SELECT COUNT(*) FROM races r WHERE r.place_code = d.place_code AND r.race_date = d.race_date
        AND (EXISTS (SELECT 1 FROM entries e WHERE e.race_id = r.race_id)
             OR EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id))),
    (SELECT COUNT(*) FROM races r WHERE r.place_code = d.place_code AND r.race_date = d.race_date
        AND EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id) AND NOT {PARTIAL_RESULT}),
    (SELECT COUNT(*) FROM resource_state s
      WHERE s.resource > 'result/' || d.place_code || '/' || d.race_date || '/'
        AND s.resource < 'result/' || d.place_code || '/' || d.race_date || '0' AND s.state = 'gone'),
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
                AND w.last_seen_at >= d.race_date || 'T' || COALESCE(r.vote_close_time, r.start_time, '24:00')))"
    )
}

pub(super) const DAY_JOINS: &str =
    "LEFT JOIN race_days rd ON rd.place_code = d.place_code AND rd.race_date = d.race_date
    LEFT JOIN meetings m ON m.meeting_id = rd.meeting_id";

pub(super) fn day_row(r: &Row<'_>) -> rusqlite::Result<DayRow> {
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
        no_result: r.get(9)?,
        first_start: r.get(10)?,
        odds: r.get(11)?,
    })
}

impl DayRow {
    /// この日のレースの数。最終レースが分からなければ、集めた数
    fn total(&self) -> i64 {
        self.final_race_no.unwrap_or(self.races)
    }
}

impl Store {
    /// 開催のあった月。新しい順
    pub fn day_months(&self, place: Option<i64>) -> Result<Vec<DayMonth>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT race_date FROM {ALL_DAYS} WHERE ?1 IS NULL OR place_code = ?1 ORDER BY race_date DESC"
        ))?;
        let mut rows = stmt.query([place])?;
        let mut months: Vec<DayMonth> = Vec::new();
        while let Some(r) = rows.next()? {
            let date: String = r.get(0)?;
            let month = date.get(..7).unwrap_or(&date);
            if months.last().is_none_or(|m| m.month != month) {
                months.push(DayMonth { month: month.to_owned(), count: 0, dates: Vec::new() });
            }
            if let Some(last) = months.last_mut() {
                last.count += 1;
                if last.dates.last() != Some(&date) {
                    last.dates.push(date);
                }
            }
        }
        Ok(months)
    }

    /// `month`("2026-12" の形)の開催日。新しい順
    pub fn days(&self, place: Option<i64>, month: &str) -> Result<Vec<DayRow>, StoreError> {
        // 数を数えるのは、表示する行だけにする
        let columns = day_columns();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {columns}
               FROM (SELECT * FROM {ALL_DAYS}
                      WHERE (:place IS NULL OR place_code = :place) AND substr(race_date, 1, 7) = :month) d {DAY_JOINS}
              ORDER BY d.race_date DESC, d.place_code"
        ))?;
        let rows = stmt.query_map(named_params! { ":place": place, ":month": month }, day_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// オッズが欠けている日のうち、`gap_days` で選んだ範囲のもの。まだ集めていない日も入る。
    /// いつまで取れるか分からないので、古い日から
    pub fn odds_gaps(&self, place: Option<i64>, now: DateTime) -> Result<OddsGaps, StoreError> {
        let within = self.gap_days()?;
        let from = policy::watched_days(within, now).0.to_string();
        let mut days = self.missing_odds(place, now)?;
        let shown = days.split_off(days.partition_point(|d| d.date < from));
        let choices = WATCH_CHOICES.to_vec();
        let open = self.setting(GAPS_OPEN)?.as_deref() == Some("1");
        Ok(OddsGaps { within, choices, days: shown, older: days.len(), open })
    }

    /// オッズが足りない日を、何日前まで並べるか。`None` なら、見つかったすべて
    pub fn gap_days(&self) -> Result<Option<i64>, StoreError> {
        Ok(match self.setting(GAP_DAYS)?.as_deref() {
            Some(ALL_GAPS) => None,
            saved => {
                let days = saved.and_then(|v| v.parse().ok()).filter(|d| WATCH_CHOICES.contains(d));
                Some(days.unwrap_or(DEFAULT_WATCH))
            }
        })
    }

    /// 選べない日数なら、変えずに偽を返す
    pub fn set_gap_days(&self, within: Option<i64>) -> Result<bool, StoreError> {
        let known = within.is_none_or(|days| WATCH_CHOICES.contains(&days));
        if known {
            let value = within.map_or(ALL_GAPS.to_owned(), |days| days.to_string());
            self.set_setting(GAP_DAYS, Some(&value))?;
        }
        Ok(known)
    }

    /// 足りない日の並びを、開いておくか畳んでおくかを覚える。初めは畳んでおく
    pub fn set_gaps_open(&self, open: bool) -> Result<(), StoreError> {
        self.set_setting(GAPS_OPEN, Some(if open { "1" } else { "0" }))
    }

    /// 終わった開催日のうち、オッズが欠けているもの。古い日から
    fn missing_odds(&self, place: Option<i64>, now: DateTime) -> Result<Vec<DayRow>, StoreError> {
        let (from, before) = policy::watched_days(None, now);
        let columns = day_columns();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {columns}
               FROM (SELECT * FROM (SELECT * FROM {ALL_DAYS} UNION {PAST_DAYS})
                      WHERE (:place IS NULL OR place_code = :place)
                        AND race_date >= :from AND race_date < :before) d {DAY_JOINS}
              ORDER BY d.race_date, d.place_code"
        ))?;
        let params = named_params! {
            ":place": place, ":from": from.to_string(), ":before": before.to_string(),
            ":first": day_start(from), ":end": day_start(before),
        };
        let days = stmt.query_map(params, day_row)?.collect::<Result<Vec<_>, _>>()?;
        let mut gaps = Vec::new();
        for day in days {
            let missing = if day.races > 0 {
                day.odds < day.total()
            } else {
                !policy::had_no_races(&self.conn, day.place, &day.date, now)?
            };
            if missing {
                gaps.push(day);
            }
        }
        Ok(gaps)
    }

    /// 場と日付の組を集めると、何件送ることになるか。取り直すかどうかは、集めるときと同じ決まりで見る
    pub fn collect_plan(&self, days: &[(u8, Date)], now: DateTime) -> Result<CollectPlan, StoreError> {
        let mut plan = CollectPlan::default();
        let dates = || days.iter().map(|(_, date)| *date);
        let (Some(from), Some(to)) = (dates().min(), dates().max()) else { return Ok(plan) };
        let held = self
            .conn
            .prepare_cached(&format!(
                "SELECT place_code, race_date FROM (SELECT * FROM {ALL_DAYS} UNION {PAST_DAYS})
                  WHERE race_date BETWEEN :from AND :to"
            ))?
            .query_map(
                named_params! {
                    ":from": from.to_string(), ":to": to.to_string(),
                    ":first": day_start(from), ":end": day_start(to) + 1000,
                },
                |r| Ok((r.get(0)?, r.get(1)?)),
            )?
            .collect::<Result<HashSet<(i64, String)>, _>>()?;
        for &(place, date) in days {
            let first = Resource::Info(RaceKey::new(place.into(), date, 1)?);
            if !held.contains(&(place.into(), date.to_string())) || self.is_empty(&first)? {
                plan.unknown += i64::from(self.should_fetch(&first, now)?);
                continue;
            }
            let needs = self.day_needs(place, date, now)?.len() as i64;
            plan.requests += needs;
            plan.days += i64::from(needs > 0);
        }
        Ok(plan)
    }

    /// 集めたレースの中に、結果がないか、途中のままのものがある日。
    /// 選手の戦績から1レースだけ集めた日もあるので、手を付けていないレースは数えない。
    /// 結果は後からでも取れるので、新しい日から。オッズも足りない日は `odds_gaps` にあるので除く
    pub fn result_gaps(&self, place: Option<i64>, now: DateTime) -> Result<Vec<DayRow>, StoreError> {
        let (from, before) = policy::watched_days(self.gap_days()?, now);
        let from = from.to_string();
        let columns = day_columns();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {columns}
               FROM (SELECT DISTINCT place_code, race_date FROM races r
                      WHERE (:place IS NULL OR place_code = :place) AND race_date < :before
                        AND CASE WHEN EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id) THEN {PARTIAL_RESULT}
                                 ELSE EXISTS (SELECT 1 FROM entries e WHERE e.race_id = r.race_id) END
                        AND NOT EXISTS (SELECT 1 FROM resource_state s WHERE s.state = 'gone'
                              AND s.resource = 'result/' || place_code || '/' || race_date || '/' || race_no)) d {DAY_JOINS}
              ORDER BY d.race_date DESC, d.place_code"
        ))?;
        let rows =
            stmt.query_map(named_params! { ":place": place, ":before": before.to_string() }, day_row)?;
        let mut days = rows.collect::<Result<Vec<_>, _>>()?;
        days.retain(|d| d.date < from || d.odds >= d.total());
        Ok(days)
    }

    /// 1開催日。まだ集めていなくても、開催があったと分かっていれば返す
    pub fn day(&self, place: i64, race_date: Date) -> Result<Option<DayDetail>, StoreError> {
        let date = race_date.to_string();
        let columns = day_columns();
        let day = self
            .conn
            .prepare_cached(&format!(
                "SELECT {columns} FROM (SELECT * FROM {ALL_DAYS} UNION {PAST_DAYS}) d {DAY_JOINS}
                  WHERE d.place_code = :place AND d.race_date = :date"
            ))?
            .query_row(
                named_params! {
                    ":place": place, ":date": date,
                    ":first": day_start(race_date), ":end": day_start(race_date) + 1000,
                },
                day_row,
            )
            .optional()?;
        let Some(day) = day else { return Ok(None) };
        let times = self.race_times(place, race_date, self.hold_today(race_date)?.as_ref())?;
        let ids = self
            .conn
            .prepare_cached(
                "SELECT race_id FROM races WHERE place_code = ?1 AND race_date = ?2 ORDER BY race_no",
            )?
            .query_map((place, &date), |r| r.get(0))?
            .collect::<Result<Vec<i64>, _>>()?;
        let mut races = self.race_lines(&ids, Some(BetType::Trifecta.code()), None)?;
        for race in &mut races {
            race.start_time = times.iter().find(|t| t.race_no == race.race_no).and_then(|t| t.start.clone());
        }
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
        let in_meeting = self.period(place, race_date)?.is_some();
        Ok(Some(DayDetail { day, races, prev, next, in_meeting }))
    }

    /// 本日の開催。保存してあるものだけを見る
    pub fn today(&self, now: DateTime) -> Result<TodayView, StoreError> {
        let today = now.date();
        let date = today.to_string();
        // 前の日の応答に入っている時刻や「明日」は使わない
        let hold = self.hold_today(today)?;
        let body = hold.as_ref().map_or(&Value::Null, |(_, body)| body);
        let live = parse::live_info(body);
        let (coming, next) = parse::coming_meetings(body);
        let columns = day_columns();
        let days = self
            .conn
            .prepare_cached(&format!(
                "SELECT {columns} FROM {ALL_DAYS} d {DAY_JOINS} WHERE d.race_date = ?1 ORDER BY d.place_code"
            ))?
            .query_map([&date], day_row)?
            .collect::<Result<Vec<_>, _>>()?;
        let favorites = self.favorite_runs(today, hold.as_ref())?;
        let mut meetings = Vec::new();
        for day in days {
            let times = self.race_times(day.place, today, hold.as_ref())?;
            let next = next_race(&times, today, now);
            let last = times.iter().find(|t| Some(t.race_no) == day.final_race_no);
            let live = live.iter().find(|l| l.place_code == day.place).cloned();
            meetings.push(LiveMeeting {
                finished: next.is_none() && last.is_some_and(|t| moment(today, t.start.as_deref()).is_some()),
                next,
                live_start_time: live.as_ref().and_then(|l| l.live_start_time.clone()),
                live_end_time: live.and_then(|l| l.live_end_time),
                day,
            });
        }
        Ok(TodayView {
            favorites,
            date,
            checked_at: hold.map(|(checked_at, _)| checked_at),
            meetings,
            tomorrow: coming.into_iter().map(coming_row).collect(),
            next: next.into_iter().map(coming_row).collect(),
            recent: self.recent_days(today)?,
        })
    }

    /// 出走表か結果のある、`today` より前の開催日。新しい順
    fn recent_days(&self, today: Date) -> Result<Vec<DayRow>, StoreError> {
        let columns = day_columns();
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {columns}
               FROM (SELECT DISTINCT place_code, race_date FROM races r
                      WHERE race_date < ?1
                        AND (EXISTS (SELECT 1 FROM entries e WHERE e.race_id = r.race_id)
                             OR EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id))
                      ORDER BY race_date DESC, place_code LIMIT ?2) d {DAY_JOINS}
              ORDER BY d.race_date DESC, d.place_code"
        ))?;
        let rows = stmt.query_map((today.to_string(), RECENT_DAYS), day_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn favorite_runs(
        &self,
        today: Date,
        hold: Option<&(String, Value)>,
    ) -> Result<Option<Vec<FavoriteRun>>, StoreError> {
        if self.favorites()?.is_empty() {
            return Ok(None);
        }
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT r.place_code, r.race_date, r.race_no, r.race_name, r.start_time, e.car_no, e.player_code,
                    COALESCE(p.name, e.player_code), e.handicap_m, {ABSENT}, x.race_id IS NOT NULL,
                    x.finish_order, x.accident_name, r.voided
               FROM races r JOIN entries e USING (race_id)
               LEFT JOIN players p USING (player_code)
               LEFT JOIN results x ON x.race_id = r.race_id AND x.car_no = e.car_no
              WHERE r.race_date IN (?1, ?2) AND e.player_code IN (SELECT player_code FROM user_favorites)
              ORDER BY r.race_date, r.start_time IS NULL, r.start_time, r.race_id, e.car_no"
        ))?;
        let rows = stmt.query_map((today.to_string(), today.saturating_add(1.day()).to_string()), |r| {
            Ok(FavoriteRun {
                place: r.get(0)?,
                date: r.get(1)?,
                race_no: r.get(2)?,
                race_name: r.get(3)?,
                start_time: r.get(4)?,
                close_at: None,
                car_no: r.get(5)?,
                player_code: r.get(6)?,
                player_name: r.get(7)?,
                handicap_m: r.get(8)?,
                absent: r.get(9)?,
                has_result: r.get(10)?,
                finish_order: r.get(11)?,
                accident_name: r.get(12)?,
                voided: r.get(13)?,
            })
        })?;
        let mut runs: Vec<FavoriteRun> = rows.collect::<Result<_, _>>()?;
        for date in [today, today.saturating_add(1.day())] {
            let day = date.to_string();
            let places: BTreeSet<i64> = runs.iter().filter(|r| r.date == day).map(|r| r.place).collect();
            for place in places {
                // 時刻は、締切前の知らせと同じものを見る
                let times = self.race_times(place, date, hold.filter(|_| date == today))?;
                for run in runs.iter_mut().filter(|r| r.place == place && r.date == day) {
                    let time = times.iter().find(|t| t.race_no == run.race_no);
                    run.start_time = time.and_then(|t| t.start.clone());
                    run.close_at = moment(date, time.and_then(|t| t.close.as_deref())).map(stamp);
                }
            }
        }
        Ok(Some(runs))
    }
}
