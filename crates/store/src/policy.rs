//! 取り直すかどうかの判断。アクセスを減らす要なので、ここだけに置く。

use crate::{StoreError, clock::stamp};
use jiff::{
    Span,
    civil::{Date, DateTime, Time},
};
use parse::{RaceKey, Resource};
use rusqlite::{Connection, OptionalExtension};

/// 「0件」だった資源を、開催日から何日まで確かめ直すか
const EMPTY_RETRY_DAYS: i64 = 7;
/// 開催当日に同じ資源を取り直すまでの時間
const SAME_DAY_MINUTES: i64 = 10;
/// 発走から結果が出るまでの、少なくともかかる時間
const RESULT_AFTER_MINUTES: i64 = 5;
/// オッズが足りない日を、何日前まで知らせるか。選べる日数と、選ばないときの日数。
/// 公式サイトにいつまで残るかは分かっていない(70 日前のものは取れた)。初めは、一覧が長くなりすぎない長さにしておく
pub(crate) const WATCH_CHOICES: [i64; 2] = [31, 60];
pub(crate) const DEFAULT_WATCH: i64 = 31;
/// 日付が変わっても、この時刻までは前の日の開催が続いているとみなす。
/// ミッドナイト開催の中継は 24:05 まである
const DAY_STARTS_AT: i8 = 1;

/// 当日に取った結果が、まだ途中か。`r` はレースの行。
/// 公式サイトは、上位3台だけの、タイムのない結果を先に出すことがある。開催日より後に取ったものは、それで確定とみなす
pub(crate) const PARTIAL_RESULT: &str = "(EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id)
      AND EXISTS (SELECT 1 FROM resource_state s WHERE s.state = 'provisional'
            AND s.resource = 'result/' || r.place_code || '/' || r.race_date || '/' || r.race_no)
      AND (EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id
                      AND x.finish_order IS NOT NULL AND x.race_ms IS NULL)
           OR EXISTS (SELECT 1 FROM entries e WHERE e.race_id = r.race_id AND NOT e.absent AND NOT EXISTS (
                      SELECT 1 FROM results x WHERE x.race_id = e.race_id AND x.car_no = e.car_no))))";

fn is_partial(conn: &Connection, race: &RaceKey) -> Result<bool, StoreError> {
    let sql = format!("SELECT {PARTIAL_RESULT} FROM races r WHERE race_id = ?1");
    Ok(conn.prepare_cached(&sql)?.query_row([race.id()], |r| r.get(0)).optional()?.unwrap_or(false))
}

/// 開催の区切りで数えた今日
fn racing_day(now: DateTime) -> Date {
    now.saturating_sub(Span::new().hours(DAY_STARTS_AT)).date()
}

/// 開催が終わっていて、オッズが足りなければ知らせる日の範囲(始まりを含み、終わりを含まない)。
/// `within` は何日前までかで、`None` ならいちばん古い日から
pub(crate) fn watched_days(within: Option<i64>, now: DateTime) -> (Date, Date) {
    let today = racing_day(now);
    (within.map_or(Date::ZERO, |days| today.saturating_sub(Span::new().days(days))), today)
}

/// 1R が0件だったので、開催はなかったとみなす日か。また確かめる時期が来れば偽に戻る
pub(crate) fn had_no_races(
    conn: &Connection,
    place: i64,
    date: &str,
    now: DateTime,
) -> Result<bool, StoreError> {
    let first: Resource = format!("info/{place}/{date}/1").parse()?;
    let blank: Option<bool> = conn
        .prepare_cached("SELECT state IN ('empty', 'gone') FROM resource_state WHERE resource = ?1")?
        .query_row([first.to_string()], |r| r.get(0))
        .optional()?;
    Ok(blank == Some(true) && !should_fetch(conn, &first, now)?)
}

/// 結果が出はじめるはずの時刻。発走時刻が分からなければ None
fn finish_expected_at(conn: &Connection, race: &RaceKey) -> Result<Option<DateTime>, StoreError> {
    let start: Option<String> = conn
        .query_row("SELECT start_time FROM races WHERE race_id = ?1", [race.id()], |r| r.get(0))
        .optional()?
        .flatten();
    let Some(start) = start.and_then(|s| s.parse::<Time>().ok()) else { return Ok(None) };
    Ok(Some(race.date.to_datetime(start).saturating_add(Span::new().minutes(RESULT_AFTER_MINUTES))))
}

/// 結果がそろったレースの、走り終えた後に確かめた内容か。その後に変わるのは、場の天候だけだった。
/// 発走時の天候は、そろった結果と同じころに入る。先に取ったレース情報に、まだ入っていないことがある
fn is_settled(
    conn: &Connection,
    resource: &Resource,
    race: &RaceKey,
    checked_at: &str,
) -> Result<bool, StoreError> {
    if finish_expected_at(conn, race)?.is_none_or(|t| checked_at < stamp(t).as_str()) {
        return Ok(false);
    }
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id) AND NOT {PARTIAL_RESULT}
                AND (?2 OR r.race_weather IS NOT NULL)
           FROM races r WHERE race_id = ?1"
    );
    let needs_no_weather = !matches!(resource, Resource::Info(_));
    Ok(conn
        .prepare_cached(&sql)?
        .query_row((race.id(), needs_no_weather), |r| r.get(0))
        .optional()?
        .unwrap_or(false))
}

pub(crate) fn record(
    conn: &Connection,
    resource: &Resource,
    raw_id: Option<i64>,
    blank: bool,
    parsed_by: i64,
    now: DateTime,
) -> Result<(), StoreError> {
    let state = match resource.race() {
        Some(race) if blank => {
            let limit = race.date.saturating_add(Span::new().days(EMPTY_RETRY_DAYS));
            if now.date() > limit || odds_are_void(conn, resource, race)? { "gone" } else { "empty" }
        }
        Some(race) if racing_day(now) > race.date => "final",
        None if blank => "empty",
        _ => "provisional",
    };
    // 前に取れていた内容があれば、後から0件と言われても消さない。もう取れない時期なら、それで確定にする
    conn.execute(
        "INSERT INTO resource_state (resource, state, raw_id, checked_at, parsed_by)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (resource) DO UPDATE SET
            checked_at = excluded.checked_at,
            state     = CASE WHEN ?6 AND state IN ('provisional','final')
                             THEN IIF(excluded.state = 'gone', 'final', state) ELSE excluded.state END,
            raw_id    = CASE WHEN ?6 AND state IN ('provisional','final') THEN raw_id ELSE excluded.raw_id END,
            parsed_by = CASE WHEN ?6 AND state IN ('provisional','final') THEN parsed_by ELSE excluded.parsed_by END",
        (resource.to_string(), state, raw_id, stamp(now), parsed_by, blank),
    )?;
    Ok(())
}

/// 不成立になったレースのオッズは、公式サイトから消えていて、待っても出てこない
fn odds_are_void(conn: &Connection, resource: &Resource, race: &RaceKey) -> Result<bool, StoreError> {
    Ok(matches!(resource, Resource::Odds(_))
        && conn
            .prepare_cached("SELECT EXISTS (SELECT 1 FROM races WHERE race_id = ?1 AND voided)")?
            .query_row([race.id()], |r| r.get(0))?)
}

pub(crate) fn should_fetch(
    conn: &Connection,
    resource: &Resource,
    now: DateTime,
) -> Result<bool, StoreError> {
    if let Resource::Result(race) = resource
        && finish_expected_at(conn, race)?.is_some_and(|t| now < t)
    {
        return Ok(false);
    }
    let known: Option<(String, String)> = conn
        .query_row(
            "SELECT state, checked_at FROM resource_state WHERE resource = ?1",
            [resource.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((state, checked_at)) = known else { return Ok(true) };
    let older_than = |span: Span| checked_at < stamp(now.saturating_sub(span));

    let Some(race) = resource.race() else {
        // 日付が変われば、開催の顔ぶれも変わる
        if *resource == Resource::HoldToday && checked_at[..10] != *now.date().to_string() {
            return Ok(true);
        }
        return Ok(older_than(match resource {
            Resource::HoldToday => Span::new().minutes(SAME_DAY_MINUTES),
            Resource::HoldRecent(_) => Span::new().days(1),
            Resource::Profile(_) => Span::new().days(7),
            _ => Span::new().days(30),
        }));
    };
    let today = racing_day(now);
    let after_race_day = today > race.date;
    Ok(match state.as_str() {
        "final" | "gone" => false,
        // 結果は一度そろえば変わりにくいので、当日は取り直さない
        "provisional" if !after_race_day && matches!(resource, Resource::Result(_)) => {
            older_than(Span::new().minutes(SAME_DAY_MINUTES)) && is_partial(conn, race)?
        }
        "provisional" if !after_race_day && is_settled(conn, resource, race, &checked_at)? => false,
        "provisional" | "empty" if after_race_day => checked_at < stamp(today.at(DAY_STARTS_AT, 0, 0, 0)),
        _ => older_than(Span::new().minutes(SAME_DAY_MINUTES)),
    })
}
