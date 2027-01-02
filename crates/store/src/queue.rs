//! 収集の依頼と、送信の記録。アプリを閉じても残る。

use crate::{Store, StoreError, clock::stamp};
use jiff::civil::{Date, DateTime};
use parse::{ParseError, RaceKey, Resource};
use rusqlite::{Connection, OptionalExtension};
use std::{fmt, str::FromStr};

/// 最終レースの番号が分からないとき
const USUAL_RACES: i64 = 12;

pub(crate) const HALT_REASON: &str = "collector_halt";
pub(crate) const HOLD_UNTIL: &str = "collector_hold_until";

/// 依頼の1件。文字列の形は DB に残るので変えない
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Job {
    Fetch(Resource),
    /// 1場の1日分
    Day {
        place: u8,
        date: Date,
    },
    /// 本日開催している場のすべて
    Today,
    /// 1場の、公式の一覧に載っている最近の開催
    Recent(u8),
}

impl fmt::Display for Job {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Job::Fetch(r) => r.fmt(f),
            Job::Day { place, date } => write!(f, "day/{place}/{date}"),
            Job::Today => f.write_str("today"),
            Job::Recent(place) => write!(f, "recent/{place}"),
        }
    }
}

impl FromStr for Job {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || ParseError::Invalid("job", s.to_owned());
        let parts: Vec<&str> = s.split('/').collect();
        Ok(match parts.as_slice() {
            ["today"] => Job::Today,
            ["recent", place] => Job::Recent(place.parse().map_err(|_| bad())?),
            ["day", place, date] => {
                Job::Day { place: place.parse().map_err(|_| bad())?, date: date.parse().map_err(|_| bad())? }
            }
            _ => Job::Fetch(s.parse()?),
        })
    }
}

/// 小さいほど先に送る
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    /// 画面を開いた人が待っている
    Screen = 0,
    Today = 1,
    Past = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub id: i64,
    pub job: Job,
    pub force: bool,
    pub attempts: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct QueueCounts {
    pub queued: i64,
    pub done: i64,
    pub failed: i64,
}

fn insert(conn: &Connection, jobs: &[Job], priority: Priority, force: bool) -> Result<(), StoreError> {
    // 同じ依頼が待っていれば増やさず、急ぐほうに合わせる
    let mut stmt = conn.prepare_cached(
        "INSERT INTO collect_tasks (resource, priority, force) VALUES (?1, ?2, ?3)
         ON CONFLICT (resource) WHERE state = 'queued' DO UPDATE SET
            priority = MIN(priority, excluded.priority),
            force    = MAX(force, excluded.force)",
    )?;
    // 頼み直したら、前の失敗はもう見せない
    let mut forget =
        conn.prepare_cached("DELETE FROM collect_tasks WHERE state = 'failed' AND resource = ?1")?;
    for job in jobs {
        let job = job.to_string();
        forget.execute([&job])?;
        stmt.execute((&job, priority as i64, force))?;
    }
    Ok(())
}

impl Store {
    /// `force` は、保存済みでも取り直すとき(人が「再取得」を押したとき)だけ真にする
    pub fn enqueue(&mut self, jobs: &[Job], priority: Priority, force: bool) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        // 前の収集がすべて終わっていれば、進み具合の数え直しを始める
        tx.execute(
            "DELETE FROM collect_tasks WHERE state <> 'queued'
                AND NOT EXISTS (SELECT 1 FROM collect_tasks WHERE state = 'queued')",
            [],
        )?;
        insert(&tx, jobs, priority, force)?;
        tx.commit()?;
        Ok(())
    }

    /// 次に処理する依頼。`screen_only` なら、画面からの依頼だけを見る
    pub fn next_task(&self, screen_only: bool) -> Result<Option<Task>, StoreError> {
        let limit = if screen_only { Priority::Screen } else { Priority::Past };
        let row: Option<(i64, String, bool, i64)> = self
            .conn
            .prepare_cached(
                "SELECT task_id, resource, force, attempts FROM collect_tasks
                  WHERE state = 'queued' AND priority <= ?1
                  ORDER BY priority, attempts, task_id LIMIT 1",
            )?
            .query_row([limit as i64], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .optional()?;
        row.map(|(id, job, force, attempts)| Ok(Task { id, job: job.parse()?, force, attempts })).transpose()
    }

    pub fn finish_task(&self, id: i64) -> Result<(), StoreError> {
        self.conn.execute("UPDATE collect_tasks SET state = 'done' WHERE task_id = ?1", [id])?;
        Ok(())
    }

    /// 依頼を、もっと細かい依頼に置き換える。元の依頼と同じ優先度で並ぶ
    pub fn expand_task(&mut self, id: i64, jobs: &[Job]) -> Result<(), StoreError> {
        let tx = self.conn.transaction()?;
        let priority =
            match tx.query_row("SELECT priority FROM collect_tasks WHERE task_id = ?1", [id], |r| {
                r.get::<_, i64>(0)
            })? {
                0 => Priority::Screen,
                1 => Priority::Today,
                _ => Priority::Past,
            };
        insert(&tx, jobs, priority, false)?;
        tx.execute("UPDATE collect_tasks SET state = 'done' WHERE task_id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// 失敗を記録する。`give_up` が偽なら、後でもう一度試す
    pub fn fail_task(&self, id: i64, error: &str, give_up: bool) -> Result<(), StoreError> {
        self.conn.execute(
            "UPDATE collect_tasks SET attempts = attempts + 1, last_error = ?2,
                state = CASE WHEN ?3 THEN 'failed' ELSE state END
              WHERE task_id = ?1",
            (id, error, give_up),
        )?;
        Ok(())
    }

    /// 待っている依頼をすべて取り消す。保存したデータには触れない
    pub fn clear_queue(&self) -> Result<usize, StoreError> {
        Ok(self.conn.execute("DELETE FROM collect_tasks WHERE state = 'queued'", [])?)
    }

    pub fn queue_counts(&self) -> Result<QueueCounts, StoreError> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FILTER (WHERE state = 'queued'),
                    COUNT(*) FILTER (WHERE state = 'done'),
                    COUNT(*) FILTER (WHERE state = 'failed')
               FROM collect_tasks",
            [],
            |r| Ok(QueueCounts { queued: r.get(0)?, done: r.get(1)?, failed: r.get(2)? }),
        )?)
    }

    /// 画面で人が待っている依頼
    pub fn screen_jobs(&self) -> Result<Vec<String>, StoreError> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT resource FROM collect_tasks WHERE state = 'queued' AND priority = ?1")?;
        let rows = stmt.query_map([Priority::Screen as i64], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// あきらめた依頼と、その理由。新しい順
    pub fn failures(&self, limit: i64) -> Result<Vec<(String, String)>, StoreError> {
        let mut stmt = self.conn.prepare(
            "SELECT resource, COALESCE(last_error, '') FROM collect_tasks
              WHERE state = 'failed' ORDER BY task_id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map([limit], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 「0件」と答えられた資源か
    pub fn is_empty(&self, resource: &Resource) -> Result<bool, StoreError> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM resource_state WHERE resource = ?1 AND state IN ('empty', 'gone'))",
            [resource.to_string()],
            |r| r.get(0),
        )?)
    }

    /// その日の最終レースの番号
    pub fn final_race_no(&self, place: u8, date: Date) -> Result<Option<i64>, StoreError> {
        Ok(self
            .conn
            .query_row(
                "SELECT final_race_no FROM race_days WHERE place_code = ?1 AND race_date = ?2",
                (place, date.to_string()),
                |r| r.get(0),
            )
            .optional()?
            .flatten())
    }

    /// 開催があった日の1日分のうち、これから取りに行くもの。最終レースが分からなければ、12 レースとみなす
    pub fn day_needs(&self, place: u8, date: Date, now: DateTime) -> Result<Vec<Resource>, StoreError> {
        let last = self.final_race_no(place, date)?.unwrap_or(USUAL_RACES);
        let mut needs = Vec::new();
        for race_no in 1..=last {
            let key = RaceKey::new(place.into(), date, race_no)?;
            for r in [Resource::Info(key), Resource::Program(key), Resource::Result(key), Resource::Odds(key)]
            {
                if self.should_fetch(&r, now)? {
                    needs.push(r);
                }
            }
        }
        Ok(needs)
    }

    /// 送る直前に呼ぶ。途中でアプリが落ちても、送った数には入る
    pub fn log_request(&self, target: &str, now: DateTime) -> Result<i64, StoreError> {
        self.conn.execute(
            "INSERT INTO request_log (sent_at, resource, status) VALUES (?1, ?2, NULL)",
            (stamp(now), target),
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn log_response(&self, request: i64, status: u16) -> Result<(), StoreError> {
        self.conn.execute("UPDATE request_log SET status = ?2 WHERE rowid = ?1", (request, status))?;
        Ok(())
    }

    /// その日(日本時間)に送った数。失敗した分も含む
    pub fn requests_on(&self, day: Date) -> Result<i64, StoreError> {
        let next = day.saturating_add(jiff::Span::new().days(1));
        Ok(self.conn.query_row(
            "SELECT COUNT(*) FROM request_log WHERE sent_at >= ?1 AND sent_at < ?2",
            (day.to_string(), next.to_string()),
            |r| r.get(0),
        )?)
    }

    pub fn prune_request_log(&self, before: Date) -> Result<(), StoreError> {
        self.conn.execute("DELETE FROM request_log WHERE sent_at < ?1", [before.to_string()])?;
        Ok(())
    }

    /// 収集が止まっている理由。アプリを開き直しても消えない
    pub fn halt_reason(&self) -> Result<Option<String>, StoreError> {
        self.setting(HALT_REASON)
    }

    pub fn set_halt_reason(&self, reason: Option<&str>) -> Result<(), StoreError> {
        self.set_setting(HALT_REASON, reason)
    }

    /// サイトに断られたとき、この時刻までは送らない
    pub fn hold_until(&self) -> Result<Option<DateTime>, StoreError> {
        Ok(self.setting(HOLD_UNTIL)?.and_then(|s| s.parse().ok()))
    }

    pub fn set_hold_until(&self, until: DateTime) -> Result<(), StoreError> {
        self.set_setting(HOLD_UNTIL, Some(&stamp(until)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_text_round_trips() {
        for s in ["today", "recent/3", "day/3/2026-12-26", "hold/today", "result/3/2026-12-26/1"] {
            assert_eq!(s.parse::<Job>().unwrap().to_string(), s);
        }
        for s in ["", "day/3", "day/x/2026-12-26", "day/3/2026-13-01", "recent/x"] {
            assert!(s.parse::<Job>().is_err(), "{s}");
        }
    }
}
