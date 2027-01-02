//! 1つの節(続けて開く数日の開催)を、選手ごとの着順で見る。

use super::days::{DAY_JOINS, DayRow, PAST_DAYS, day_columns, day_row, day_start};
use super::race::MeetingRun;
use crate::{Store, StoreError};
use jiff::civil::{Date, DateTime};
use parse::RaceKey;
use rusqlite::{OptionalExtension, named_params};
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct MeetingDetail {
    /// 古い順
    pub days: Vec<MeetingDay>,
    /// 最後に走ったレースの新しい順で、同じレースなら着順。優勝戦は最終日の終わりにあるので、その着順が先頭に来る
    pub riders: Vec<MeetingRider>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct MeetingDay {
    pub day: DayRow,
    /// 結果を集めてあり、画面で開けるレースの番号
    pub races: Vec<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct MeetingRider {
    pub code: String,
    pub name: String,
    pub home_place: Option<i64>,
    /// この節の出走表にある、最後のランク
    pub rank: Option<String>,
    pub favorite: bool,
    /// 古い順。集めた結果と、ほかの出走表に付いていた過去成績から
    pub runs: Vec<MeetingRun>,
}

/// 節の番号と、初日、最終日
pub(super) struct Period {
    id: i64,
    start: Date,
    end: Date,
}

impl Store {
    /// この日を含む節。まだ集めていない日でも、節の期間に入っていれば見つかる
    pub(super) fn period(&self, place: i64, date: Date) -> Result<Option<Period>, StoreError> {
        let row: Option<(i64, String, String)> = self
            .conn
            .prepare_cached(
                // 順延で、最終日が後ろへずれることがある
                "WITH known AS (SELECT meeting_id FROM race_days WHERE place_code = ?1 AND race_date = ?2)
                 SELECT meeting_id, period_start,
                        MAX(COALESCE(period_end, period_start), COALESCE(
                            (SELECT MAX(race_date) FROM race_days d WHERE d.meeting_id = m.meeting_id), period_start))
                   FROM meetings m
                  WHERE place_code = ?1
                    AND CASE WHEN EXISTS (SELECT 1 FROM known) THEN meeting_id = (SELECT meeting_id FROM known)
                             ELSE ?2 BETWEEN period_start AND period_end END
                  ORDER BY period_start DESC LIMIT 1",
            )?
            .query_row((place, date.to_string()), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .optional()?;
        Ok(row.and_then(|(id, start, end)| {
            Some(Period { id, start: start.parse().ok()?, end: end.parse().ok()? })
        }))
    }

    /// この日を含む節の、選手ごとの着順。節が分からなければ `None`
    pub fn meeting(
        &self,
        place: i64,
        date: Date,
        now: DateTime,
    ) -> Result<Option<MeetingDetail>, StoreError> {
        let Some(period) = self.period(place, date)? else { return Ok(None) };
        let mut days = self.meeting_days(place, &period)?;
        let held = |date: &str| days.iter().any(|d| d.day.date == date);

        let mut riders: BTreeMap<String, MeetingRider> = BTreeMap::new();
        let mut stmt = self.conn.prepare_cached(
            "SELECT player_code, COALESCE(p.name, player_code), p.home_place_code,
                    r.race_id, r.finish_order, r.accident_name, r.voided, f.player_code IS NOT NULL
               FROM player_runs r LEFT JOIN players p USING (player_code)
               LEFT JOIN user_favorites f USING (player_code)
              WHERE r.race_id >= ?1 AND r.race_id < ?2 AND r.race_id / 100 % 10 = ?3
              ORDER BY r.race_id",
        )?;
        let (first, end) = (day_start(period.start), day_start(period.end) + 1000);
        let mut rows = stmt.query((first, end, place))?;
        while let Some(r) = rows.next()? {
            let key = RaceKey::from_id(r.get(3)?)?;
            let run = MeetingRun {
                date: key.date.to_string(),
                race_no: key.race_no.into(),
                finish_order: r.get(4)?,
                accident_name: r.get(5)?,
                voided: r.get(6)?,
            };
            if !held(&run.date) {
                continue;
            }
            let code: String = r.get(0)?;
            let rider = match riders.entry(code.clone()) {
                std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::btree_map::Entry::Vacant(e) => e.insert(MeetingRider {
                    code,
                    name: r.get(1)?,
                    home_place: r.get(2)?,
                    rank: None,
                    favorite: r.get(7)?,
                    runs: Vec::new(),
                }),
            };
            rider.runs.push(run);
        }

        let mut stmt = self.conn.prepare_cached(
            "SELECT player_code, rank FROM entries
              WHERE race_id >= ?1 AND race_id < ?2 AND race_id / 100 % 10 = ?3 AND rank IS NOT NULL
              ORDER BY race_id",
        )?;
        let mut rows = stmt.query((first, end, place))?;
        while let Some(r) = rows.next()? {
            if let Some(rider) = riders.get_mut(&r.get::<_, String>(0)?) {
                rider.rank = Some(r.get(1)?);
            }
        }

        let mut riders: Vec<_> = riders.into_values().collect();
        riders.sort_by_cached_key(|rider| {
            let last = rider.runs.last();
            (
                Reverse(last.map(|r| (r.date.clone(), r.race_no))),
                last.and_then(|r| r.finish_order).unwrap_or(i64::MAX),
                rider.code.clone(),
            )
        });
        // これからの日は、走った人が出るまで出さない
        let today = now.date().to_string();
        days.retain(|d| {
            d.day.date < today || riders.iter().any(|r| r.runs.iter().any(|run| run.date == d.day.date))
        });
        Ok(Some(MeetingDetail { days, riders }))
    }

    /// 節の期間のうち、開催があったと分かる日。古い順
    fn meeting_days(&self, place: i64, period: &Period) -> Result<Vec<MeetingDay>, StoreError> {
        let columns = day_columns();
        let days = self
            .conn
            .prepare_cached(&format!(
                "SELECT {columns}
                   FROM (SELECT place_code, race_date FROM race_days UNION SELECT place_code, race_date FROM races
                         UNION {PAST_DAYS}) d {DAY_JOINS}
                  WHERE d.place_code = :place AND d.race_date BETWEEN :start AND :last
                    AND (rd.meeting_id IS NULL OR rd.meeting_id = :id)
                  ORDER BY d.race_date"
            ))?
            .query_map(
                named_params! {
                    ":place": place, ":id": period.id,
                    ":start": period.start.to_string(), ":last": period.end.to_string(),
                    ":first": day_start(period.start), ":end": day_start(period.end) + 1000,
                },
                day_row,
            )?
            .collect::<Result<Vec<_>, _>>()?;
        let mut races = self.conn.prepare_cached(
            "SELECT race_no FROM races r WHERE place_code = ?1 AND race_date = ?2
                AND EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id) ORDER BY race_no",
        )?;
        days.into_iter()
            .map(|day| {
                let races = races.query_map((place, &day.date), |r| r.get(0))?.collect::<Result<_, _>>()?;
                Ok(MeetingDay { day, races })
            })
            .collect()
    }
}
