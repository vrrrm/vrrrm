//! 収集の依頼と、進み具合の命令。中身は store と collector に任せる。

use crate::clock;
use crate::state::{Answer, AppState};
use crate::view::{race_key, read_date};
use collector::{Limits, RunState};
use jiff::civil::Date;
use serde::Serialize;
use store::{DayRow, Job, Priority, RaceKey, Resource, RunFilter};
use tauri::State;

/// 期間の指定を間違えて、大量の依頼を並べないための上限
const MAX_DAYS: usize = 366;
/// 川口・伊勢崎・浜松・飯塚・山陽
const PLACES: std::ops::RangeInclusive<u8> = 2..=6;

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    schema_version: i64,
    raw_responses: i64,
    races: i64,
    players: i64,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
pub struct Failure {
    job: String,
    error: String,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
#[serde(rename_all = "lowercase")]
pub enum PanelState {
    Idle,
    Running,
    /// 残りの依頼を止めている
    Paused,
    /// 断られたか、失敗が続いた
    Halted,
    /// このアプリでは収集を使えない
    Unavailable,
}

#[derive(Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "app.ts"))]
#[serde(rename_all = "camelCase")]
pub struct CollectorStatus {
    state: PanelState,
    /// 止まっている理由、または収集を使えない理由
    reason: Option<String>,
    queued: i64,
    done: i64,
    failed: i64,
    failures: Vec<Failure>,
    /// 次に処理する依頼
    next: Option<String>,
    /// 画面のボタンで頼まれて、まだ終わっていない依頼
    waiting: Vec<String>,
    /// 次に送れるまでの秒数
    wait_seconds: u64,
    sent_today: i64,
    daily_limit: i64,
}

#[tauri::command(async)]
pub fn overview(state: State<'_, AppState>) -> Answer<Overview> {
    let o = state.with_store(|s| s.overview())?;
    Ok(Overview {
        schema_version: o.schema_version,
        raw_responses: o.raw_responses,
        races: o.races,
        players: o.players,
    })
}

#[tauri::command(async)]
pub fn collector_status(state: State<'_, AppState>) -> Answer<CollectorStatus> {
    let today = clock::now().date();
    let (counts, failures, next, waiting, sent_today, halted) = state.with_store(|s| {
        let next = s.next_task(false)?.map(|t| t.job.to_string());
        Ok((
            s.queue_counts()?,
            s.failures(20)?,
            next,
            s.screen_jobs()?,
            s.requests_on(today)?,
            s.halt_reason()?,
        ))
    })?;
    let collector = state.collector();
    let wait = collector.as_ref().ok().and_then(|c| c.waiting()).map_or(0, |d| d.as_secs());
    let (panel, reason) = match collector {
        Err(e) => (PanelState::Unavailable, Some(e)),
        Ok(c) => match c.state() {
            RunState::Idle => (PanelState::Idle, None),
            RunState::Running => (PanelState::Running, None),
            RunState::Paused => (PanelState::Paused, None),
            RunState::Halted => (PanelState::Halted, halted),
        },
    };
    Ok(CollectorStatus {
        state: panel,
        reason,
        wait_seconds: wait,
        queued: counts.queued,
        done: counts.done,
        failed: counts.failed,
        failures: failures.into_iter().map(|(job, error)| Failure { job, error }).collect(),
        next,
        waiting,
        sent_today,
        daily_limit: Limits::default().per_day,
    })
}

#[tauri::command(async)]
pub fn collect_today(state: State<'_, AppState>) -> Answer<()> {
    state.collect(&[Job::Today], Priority::Today)
}

#[tauri::command(async)]
pub fn collect_recent(state: State<'_, AppState>, place: Option<u8>) -> Answer<()> {
    let jobs: Vec<Job> = match place {
        Some(place) => vec![Job::Recent(known_place(place)?)],
        None => PLACES.map(Job::Recent).collect(),
    };
    state.collect(&jobs, Priority::Past)
}

#[tauri::command(async)]
pub fn collect_range(state: State<'_, AppState>, place: u8, from: String, to: String) -> Answer<()> {
    let jobs = days(known_place(place)?, &from, &to, clock::now().date())?;
    state.collect(&jobs, Priority::Past)
}

/// オッズが欠けている日を、先に取れなくなる日から `days` 日分だけ集める
#[tauri::command(async)]
pub fn collect_gaps(state: State<'_, AppState>, place: Option<i64>, days: usize) -> Answer<()> {
    let gaps = state.with_store(|s| s.odds_gaps(place, clock::now()))?;
    let jobs = gaps.iter().take(days).map(day_job).collect::<Answer<Vec<_>>>()?;
    state.collect(&jobs, Priority::Past)
}

/// 選手の戦績のうち、まだ集めていないレースを、新しいほうから `races` レース分だけ集める
#[tauri::command(async)]
pub fn collect_player(
    state: State<'_, AppState>,
    code: String,
    filter: RunFilter,
    races: usize,
) -> Answer<()> {
    let missing = state.with_store(|s| s.uncollected(&code, &filter))?;
    let jobs: Vec<Job> = missing.into_iter().take(races).flat_map(whole).map(Job::Fetch).collect();
    state.collect(&jobs, Priority::Past)
}

/// 本日の開催の一覧だけを取り直す
#[tauri::command(async)]
pub fn fetch_today(state: State<'_, AppState>) -> Answer<()> {
    state.fetch_now([Resource::HoldToday])
}

/// 最近の開催の一覧だけを取り直す
#[tauri::command(async)]
pub fn fetch_recent(state: State<'_, AppState>, place: u8) -> Answer<()> {
    state.fetch_now([Resource::HoldRecent(known_place(place)?)])
}

#[tauri::command(async)]
pub fn fetch_odds(state: State<'_, AppState>, place: i64, date: String, race_no: i64) -> Answer<()> {
    state.fetch_now([Resource::Odds(race_key(place, &date, race_no)?)])
}

/// 1レース分をすべて取り直す。結果が訂正されたときなどに使う
#[tauri::command(async)]
pub fn fetch_race(state: State<'_, AppState>, place: i64, date: String, race_no: i64) -> Answer<()> {
    state.fetch_now(whole(race_key(place, &date, race_no)?))
}

fn whole(race: RaceKey) -> [Resource; 4] {
    [Resource::Info(race), Resource::Program(race), Resource::Result(race), Resource::Odds(race)]
}

#[tauri::command(async)]
pub fn fetch_players(state: State<'_, AppState>) -> Answer<()> {
    state.fetch_now([Resource::Players])
}

#[tauri::command(async)]
pub fn fetch_profile(state: State<'_, AppState>, code: String) -> Answer<()> {
    // 依頼は文字列で残すので、区切りの文字などが混ざらないようにする
    if code.is_empty() || !code.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(format!("選手コードが正しくありません: {code}"));
    }
    state.fetch_now([Resource::Profile(code)])
}

#[tauri::command(async)]
pub fn collector_pause(state: State<'_, AppState>) -> Answer<()> {
    state.collector()?.pause();
    Ok(())
}

#[tauri::command(async)]
pub fn collector_resume(state: State<'_, AppState>) -> Answer<()> {
    state.collector()?.resume();
    Ok(())
}

#[tauri::command(async)]
pub fn collector_clear(state: State<'_, AppState>) -> Answer<()> {
    state.with_store(|s| s.clear_queue())?;
    state.collector()?.wake();
    Ok(())
}

fn known_place(place: u8) -> Answer<u8> {
    if PLACES.contains(&place) {
        Ok(place)
    } else {
        Err(format!("場のコードが正しくありません: {place}"))
    }
}

fn day_job(day: &DayRow) -> Answer<Job> {
    let place =
        u8::try_from(day.place).map_err(|_| format!("場のコードが正しくありません: {}", day.place))?;
    Ok(Job::Day { place: known_place(place)?, date: read_date(&day.date)? })
}

fn days(place: u8, from: &str, to: &str, today: Date) -> Answer<Vec<Job>> {
    let read = |s: &str| s.parse::<Date>().map_err(|_| format!("日付が正しくありません: {s}"));
    let (from, to) = (read(from)?, read(to)?);
    if from > to {
        return Err("開始日が終了日より後になっています".to_owned());
    }
    if to > today {
        return Err("終了日は今日までにしてください".to_owned());
    }
    let days: Vec<Job> = std::iter::successors(Some(from), |d| d.tomorrow().ok())
        .take_while(|d| *d <= to)
        .take(MAX_DAYS + 1)
        .map(|date| Job::Day { place, date })
        .collect();
    if days.len() > MAX_DAYS {
        return Err(format!("一度に指定できるのは{MAX_DAYS}日までです"));
    }
    Ok(days)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_range_includes_both_ends() {
        let today = date(2026, 12, 29);
        let got = days(3, "2026-12-30", "2026-12-30", today);
        assert!(got.is_err(), "未来の日");
        let got = days(3, "2026-11-29", "2026-12-01", today).unwrap();
        assert_eq!(got.first(), Some(&Job::Day { place: 3, date: date(2026, 11, 29) }));
        assert_eq!(got.last(), Some(&Job::Day { place: 3, date: date(2026, 12, 1) }));
        assert_eq!(got.len(), 3);
    }

    #[test]
    fn a_listed_day_becomes_a_job() {
        let day = |place, date: &str| DayRow {
            place,
            date: date.to_owned(),
            title: None,
            grade_name: None,
            nighter_name: None,
            day_no: None,
            final_race_no: None,
            races: 0,
            results: 0,
            no_result: 0,
            first_start: None,
            odds: 0,
        };
        assert_eq!(day_job(&day(5, "2026-12-02")), Ok(Job::Day { place: 5, date: date(2026, 12, 2) }));
        for (place, date) in [(7, "2026-12-02"), (-1, "2026-12-02"), (5, "2026-12-32")] {
            assert!(day_job(&day(place, date)).is_err(), "{place} {date}");
        }
    }

    #[test]
    fn wrong_ranges_are_refused() {
        let today = date(2026, 12, 29);
        for (from, to) in [("2026-12-02", "2026-12-01"), ("", "2026-12-01"), ("2020-01-01", "2026-12-01")] {
            assert!(days(3, from, to, today).is_err(), "{from} {to}");
        }
        assert!(known_place(1).is_err() && known_place(7).is_err() && known_place(2).is_ok());
    }
}
