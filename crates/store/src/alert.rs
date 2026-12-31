//! 投票の締切の前に知らせるレース。いつ知らせるかをここで決め、通知を出すのはアプリに任せる。
//! 知らせるために公式サイトへ送ることはしない。

use crate::clock::stamp;
use crate::read::moment;
use crate::{Store, StoreError};
use jiff::{Span, civil::DateTime};
use parse::RaceKey;
use serde::Serialize;

const ALERT_MINUTES: &str = "alert_minutes";
/// 締切の何分前に知らせるか。選べる値と、選ばないときの値
const ALERT_CHOICES: [i64; 7] = [1, 2, 3, 5, 10, 15, 30];
const DEFAULT_MINUTES: i64 = 5;

/// 知らせると決めたレース
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AlertRow {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub race_name: Option<String>,
    pub start_at: Option<String>,
    /// 投票締切の日時。発走と同じく、後から変わることがある
    pub close_at: Option<String>,
    /// この時刻を公式サイトで確かめたとき
    pub checked_at: Option<String>,
    /// 知らせた時刻。まだなら `None`
    pub notified_at: Option<String>,
}

/// 締切前の知らせの、今の様子
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct AlertView {
    /// 読んだときの日本時間。画面は、ここから数えて残り時間を出す
    pub now: String,
    /// 締切の何分前に知らせるか
    pub minutes: i64,
    pub choices: Vec<i64>,
    /// 締切の早い順
    pub races: Vec<AlertRow>,
    /// 最後の通知を出せなかった理由。アプリが入れる
    pub error: Option<String>,
}

impl Store {
    pub fn alert_view(&self, now: DateTime) -> Result<AlertView, StoreError> {
        Ok(AlertView {
            now: stamp(now),
            minutes: self.alert_minutes()?,
            choices: ALERT_CHOICES.to_vec(),
            races: self.alerts(now)?,
            error: None,
        })
    }

    /// 知らせるレースに足す。締切の時刻が分からないか、もう過ぎていれば、足さずに偽を返す
    pub fn add_alert(&self, race: &RaceKey, now: DateTime) -> Result<bool, StoreError> {
        let row = self.alert_row(race, None)?;
        if row.close_at.is_none_or(|close| close <= stamp(now)) {
            return Ok(false);
        }
        // 前の日までのものは、もう使わない
        let today = RaceKey { date: now.date(), place: 0, race_no: 0 }.id();
        self.conn.execute("DELETE FROM user_alerts WHERE race_id < ?1", [today])?;
        self.conn.execute(
            "INSERT INTO user_alerts (race_id, created_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
            (race.id(), stamp(now)),
        )?;
        Ok(true)
    }

    pub fn remove_alert(&self, race: &RaceKey) -> Result<(), StoreError> {
        self.conn.execute("DELETE FROM user_alerts WHERE race_id = ?1", [race.id()])?;
        Ok(())
    }

    /// 今日から後の、知らせるレース。締切の早い順
    pub fn alerts(&self, now: DateTime) -> Result<Vec<AlertRow>, StoreError> {
        let today = RaceKey { date: now.date(), place: 0, race_no: 0 }.id();
        let mut stmt =
            self.conn.prepare_cached("SELECT race_id, notified_at FROM user_alerts WHERE race_id >= ?1")?;
        let saved = stmt
            .query_map([today], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<(i64, Option<String>)>, _>>()?;
        let mut rows = saved
            .into_iter()
            .map(|(id, notified_at)| self.alert_row(&RaceKey::from_id(id)?, notified_at))
            .collect::<Result<Vec<_>, _>>()?;
        rows.sort_by(|a, b| {
            let key = |r: &AlertRow| (r.close_at.is_none(), r.close_at.clone(), r.place, r.race_no);
            key(a).cmp(&key(b))
        });
        Ok(rows)
    }

    /// 知らせる時刻になったレース。締切を過ぎたものは、知らせても間に合わないので返さない
    pub fn due_alerts(&self, now: DateTime) -> Result<Vec<AlertRow>, StoreError> {
        let until = stamp(now.saturating_add(Span::new().minutes(self.alert_minutes()?)));
        let now = stamp(now);
        let mut rows = self.alerts_waiting(&now)?;
        rows.retain(|r| r.close_at.as_ref().is_some_and(|close| *close > now && *close <= until));
        Ok(rows)
    }

    /// まだ知らせていないものだけを読む。数秒おきに呼ぶので、なければほかの表は読まない
    fn alerts_waiting(&self, now: &str) -> Result<Vec<AlertRow>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT race_id FROM user_alerts WHERE notified_at IS NULL
                AND race_id / 1000 = CAST(REPLACE(substr(?1, 1, 10), '-', '') AS INTEGER) ORDER BY race_id",
        )?;
        let ids = stmt.query_map([now], |r| r.get(0))?.collect::<Result<Vec<i64>, _>>()?;
        ids.into_iter().map(|id| self.alert_row(&RaceKey::from_id(id)?, None)).collect()
    }

    pub fn mark_alerted(&self, race: &RaceKey, now: DateTime) -> Result<(), StoreError> {
        self.conn
            .execute("UPDATE user_alerts SET notified_at = ?2 WHERE race_id = ?1", (race.id(), stamp(now)))?;
        Ok(())
    }

    fn alert_row(&self, race: &RaceKey, notified_at: Option<String>) -> Result<AlertRow, StoreError> {
        let times = self.race_times(race.place.into(), race.date, self.hold_today(race.date)?.as_ref())?;
        let time = times.into_iter().find(|t| t.race_no == i64::from(race.race_no));
        let at = |time: Option<&String>| moment(race.date, time.map(String::as_str)).map(stamp);
        Ok(AlertRow {
            place: race.place.into(),
            date: race.date.to_string(),
            race_no: race.race_no.into(),
            start_at: at(time.as_ref().and_then(|t| t.start.as_ref())),
            close_at: at(time.as_ref().and_then(|t| t.close.as_ref())),
            checked_at: time.as_ref().and_then(|t| t.checked_at.clone()),
            race_name: time.and_then(|t| t.race_name),
            notified_at,
        })
    }

    /// 締切の何分前に知らせるか
    pub fn alert_minutes(&self) -> Result<i64, StoreError> {
        let saved = self.setting(ALERT_MINUTES)?.and_then(|v| v.parse().ok());
        Ok(saved.filter(|m| ALERT_CHOICES.contains(m)).unwrap_or(DEFAULT_MINUTES))
    }

    /// 選べない値なら、変えずに偽を返す
    pub fn set_alert_minutes(&self, minutes: i64) -> Result<bool, StoreError> {
        let known = ALERT_CHOICES.contains(&minutes);
        if known {
            self.set_setting(ALERT_MINUTES, Some(&minutes.to_string()))?;
        }
        Ok(known)
    }
}
