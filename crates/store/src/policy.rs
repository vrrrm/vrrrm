//! 取り直すかどうかの判断。アクセスを減らす要なので、ここだけに置く。

use crate::{StoreError, clock::stamp};
use jiff::{Span, civil::DateTime};
use parse::Resource;
use rusqlite::{Connection, OptionalExtension};

/// 「0件」だった資源を、開催日から何日まで確かめ直すか
const EMPTY_RETRY_DAYS: i64 = 7;
/// 開催当日に同じ資源を取り直すまでの時間
const SAME_DAY_MINUTES: i64 = 10;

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
            if now.date() > limit { "gone" } else { "empty" }
        }
        Some(race) if now.date() > race.date => "final",
        None if blank => "empty",
        _ => "provisional",
    };
    // 前に取れていた内容があれば、後から0件と言われても状態は変えない
    conn.execute(
        "INSERT INTO resource_state (resource, state, raw_id, checked_at, parsed_by)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (resource) DO UPDATE SET
            checked_at = excluded.checked_at,
            state     = CASE WHEN ?6 AND state IN ('provisional','final') THEN state ELSE excluded.state END,
            raw_id    = CASE WHEN ?6 AND state IN ('provisional','final') THEN raw_id ELSE excluded.raw_id END,
            parsed_by = CASE WHEN ?6 AND state IN ('provisional','final') THEN parsed_by ELSE excluded.parsed_by END",
        (resource.to_string(), state, raw_id, stamp(now), parsed_by, blank),
    )?;
    Ok(())
}

pub(crate) fn should_fetch(
    conn: &Connection,
    resource: &Resource,
    now: DateTime,
) -> Result<bool, StoreError> {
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
        return Ok(older_than(match resource {
            Resource::HoldToday => Span::new().minutes(SAME_DAY_MINUTES),
            Resource::HoldRecent(_) => Span::new().days(1),
            Resource::Profile(_) => Span::new().days(7),
            _ => Span::new().days(30),
        }));
    };
    let after_race_day = now.date() > race.date;
    Ok(match state.as_str() {
        "final" | "gone" => false,
        "provisional" if after_race_day => true,
        // 結果は一度出れば変わりにくいので、当日は取り直さない
        "provisional" if matches!(resource, Resource::Result(_)) => false,
        "empty" if after_race_day => checked_at[..10] < *now.date().to_string(),
        _ => older_than(Span::new().minutes(SAME_DAY_MINUTES)),
    })
}
