//! レースの予定の時刻。発走と締切は当日に数分変わることがあるので、いつ確かめたものかも持つ。

use crate::clock::stamp;
use crate::{Store, StoreError};
use jiff::civil::{Date, DateTime, Time};
use parse::Resource;
use rusqlite::OptionalExtension;
use serde::Serialize;
use serde_json::Value;

/// 1レースの予定。時刻は "10:29" の形
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RaceTime {
    pub race_no: i64,
    pub race_name: Option<String>,
    pub distance_m: Option<i64>,
    pub start: Option<String>,
    pub close: Option<String>,
    pub checked_at: Option<String>,
    /// レースを集めてあるか。「本日の開催」だけで分かったものは偽
    pub saved: bool,
}

/// 次に発走するレース
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct NextRace {
    pub race_no: i64,
    pub race_name: Option<String>,
    pub distance_m: Option<i64>,
    /// 発走と投票締切の日時
    pub start_at: String,
    pub close_at: Option<String>,
    /// この時刻を公式サイトで確かめたとき
    pub checked_at: Option<String>,
    pub saved: bool,
}

/// "10:29" を、その日の日時にする
pub(crate) fn moment(date: Date, time: Option<&str>) -> Option<DateTime> {
    Some(date.to_datetime(time?.parse::<Time>().ok()?))
}

/// まだ発走していない、いちばん早いレース
pub(crate) fn next_race(times: &[RaceTime], date: Date, now: DateTime) -> Option<NextRace> {
    let ahead = times.iter().filter_map(|t| Some((moment(date, t.start.as_deref())?, t)));
    let (start, t) = ahead.filter(|(start, _)| *start > now).min_by_key(|(start, t)| (*start, t.race_no))?;
    Some(NextRace {
        race_no: t.race_no,
        race_name: t.race_name.clone(),
        distance_m: t.distance_m,
        start_at: stamp(start),
        close_at: moment(date, t.close.as_deref()).map(stamp),
        checked_at: t.checked_at.clone(),
        saved: t.saved,
    })
}

impl Store {
    /// その日に確かめた「本日の開催」と、確かめた時刻。前の日に取ったものは返さない
    pub(crate) fn hold_today(&self, date: Date) -> Result<Option<(String, Value)>, StoreError> {
        let list = Resource::HoldToday;
        let checked_at: Option<String> = self
            .conn
            .prepare_cached(
                "SELECT checked_at FROM resource_state WHERE resource = ?1 AND substr(checked_at, 1, 10) = ?2",
            )?
            .query_row((list.to_string(), date.to_string()), |r| r.get(0))
            .optional()?;
        let Some(checked_at) = checked_at else { return Ok(None) };
        Ok(Some((checked_at, self.latest_raw(&list)?.unwrap_or_default())))
    }

    /// その日のレースの予定。「本日の開催」には次の1レースの時刻しかないので、
    /// レース情報を元にして、後から確かめていればそのレースだけ差し替える
    pub(crate) fn race_times(
        &self,
        place: i64,
        date: Date,
        today: Option<&(String, Value)>,
    ) -> Result<Vec<RaceTime>, StoreError> {
        let mut times = self
            .conn
            .prepare_cached(
                "SELECT r.race_no, r.race_name, r.distance_m, r.start_time, r.vote_close_time, s.checked_at
                   FROM races r LEFT JOIN resource_state s
                     ON s.resource = 'info/' || r.place_code || '/' || r.race_date || '/' || r.race_no
                  WHERE r.place_code = ?1 AND r.race_date = ?2 ORDER BY r.race_no",
            )?
            .query_map((place, date.to_string()), |r| {
                Ok(RaceTime {
                    race_no: r.get(0)?,
                    race_name: r.get(1)?,
                    distance_m: r.get(2)?,
                    start: r.get(3)?,
                    close: r.get(4)?,
                    checked_at: r.get(5)?,
                    saved: true,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        let Some((checked_at, body)) = today else { return Ok(times) };
        for live in parse::live_info(body).into_iter().filter(|l| l.place_code == place) {
            let (Some(race_no), Some(start)) = (live.race_no, live.race_start_time) else { continue };
            let fresh = RaceTime {
                race_no,
                race_name: live.race_name,
                distance_m: live.distance_m,
                start: Some(start),
                close: live.vote_close_time,
                checked_at: Some(checked_at.clone()),
                saved: false,
            };
            match times.iter_mut().find(|t| t.race_no == race_no) {
                Some(t) if t.start.is_none() || t.checked_at.as_ref() < Some(checked_at) => {
                    *t = RaceTime {
                        race_name: t.race_name.take().or(fresh.race_name),
                        distance_m: t.distance_m.or(fresh.distance_m),
                        saved: true,
                        ..fresh
                    };
                }
                Some(_) => {}
                None => times.push(fresh),
            }
        }
        Ok(times)
    }
}
