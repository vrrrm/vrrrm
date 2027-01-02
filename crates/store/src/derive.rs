//! 解析した内容を表に書く。レース単位で消してから入れ直すので、訂正後に古い行が残らない。

use parse::{
    Meeting, MeetingDays, Odds, ParseError, Parsed, Player, Program, RaceDay, RaceInfo, RaceKey, RaceResult,
    Resource,
};
use rusqlite::{Connection, Error, ErrorCode, Result, params};
use serde_json::Value;

/// 参照される側が後になる順
const DERIVED: [&str; 11] = [
    "win_odds",
    "odds_snapshots",
    "payouts",
    "lap_positions",
    "results",
    "entries",
    "past_runs",
    "races",
    "race_days",
    "meetings",
    "players",
];

pub(crate) fn clear(conn: &Connection) -> Result<()> {
    for table in DERIVED {
        conn.execute(&format!("DELETE FROM {table}"), [])?;
    }
    Ok(())
}

/// 応答を読み、表に書く。読めないか、表に入れられない内容なら、表は前のままにして理由を返す。
/// トランザクションの中で呼ぶ
pub(crate) fn fill(
    conn: &Connection,
    resource: &Resource,
    body: &Value,
    fetched_at: &str,
    raw_id: i64,
) -> Result<Result<Parsed, ParseError>> {
    let parsed = match parse::parse(resource, body) {
        Ok(parsed) => parsed,
        Err(e) => return Ok(Err(e)),
    };
    conn.execute_batch("SAVEPOINT fill")?;
    let filled = match write(conn, resource, &parsed, fetched_at, raw_id) {
        Ok(()) => Ok(parsed),
        Err(Error::SqliteFailure(e, why)) if e.code == ErrorCode::ConstraintViolation => {
            conn.execute_batch("ROLLBACK TO fill")?;
            Err(ParseError::Unfit(why.unwrap_or_default()))
        }
        Err(e) => return Err(e),
    };
    conn.execute_batch("RELEASE fill")?;
    Ok(filled)
}

fn write(
    conn: &Connection,
    resource: &Resource,
    parsed: &Parsed,
    fetched_at: &str,
    raw_id: i64,
) -> Result<()> {
    if let Some(key) = resource.race() {
        conn.prepare_cached(
            "INSERT INTO races (race_id, place_code, race_date, race_no) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT DO NOTHING",
        )?
        .execute((key.id(), key.place, key.date.to_string(), key.race_no))?;
    }
    // 後から空の応答が来ても、前に取れた内容は消さない
    if parsed.is_blank() {
        return Ok(());
    }
    match (parsed, resource.race()) {
        (Parsed::Info(info), Some(key)) => race_info(conn, key, info),
        (Parsed::Program(p), Some(key)) => program(conn, key, p),
        (Parsed::Result(r), Some(key)) => race_result(conn, key, r),
        (Parsed::Odds(o), Some(key)) => odds(conn, key, o, fetched_at, raw_id),
        (Parsed::Schedule(list), _) => list.iter().try_for_each(|m| schedule(conn, m)),
        (Parsed::Players(list), _) => list.iter().try_for_each(|p| player(conn, p)),
        _ => Ok(()),
    }
}

/// 空の項目で既存の値を消さない。「最近の開催」の応答にはグレードが入っていない
fn meeting(conn: &Connection, m: &Meeting) -> Result<i64> {
    conn.prepare_cached(
        "INSERT INTO meetings (place_code, period_start, period_end, title, grade_code, grade_name, nighter_name)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT (place_code, period_start) DO UPDATE SET
            period_end   = COALESCE(excluded.period_end, period_end),
            title        = COALESCE(excluded.title, title),
            grade_code   = COALESCE(excluded.grade_code, grade_code),
            grade_name   = COALESCE(excluded.grade_name, grade_name),
            nighter_name = COALESCE(excluded.nighter_name, nighter_name)
         RETURNING meeting_id",
    )?
    .query_row(
        params![
            m.place_code,
            m.period_start.to_string(),
            m.period_end.map(|d| d.to_string()),
            m.title,
            m.grade_code,
            m.grade_name,
            m.nighter_name
        ],
        |r| r.get(0),
    )
}

fn race_day(conn: &Connection, place_code: i64, meeting_id: i64, day: &RaceDay) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO race_days (place_code, race_date, meeting_id, day_no, final_race_no)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (place_code, race_date) DO UPDATE SET
            meeting_id    = excluded.meeting_id,
            day_no        = COALESCE(excluded.day_no, day_no),
            final_race_no = COALESCE(excluded.final_race_no, final_race_no)",
    )?
    .execute((place_code, day.date.to_string(), meeting_id, day.day_no, day.final_race_no))?;
    Ok(())
}

fn schedule(conn: &Connection, m: &MeetingDays) -> Result<()> {
    let id = meeting(conn, &m.meeting)?;
    m.days.iter().try_for_each(|d| race_day(conn, m.meeting.place_code, id, d))
}

fn race_info(conn: &Connection, key: &RaceKey, info: &RaceInfo) -> Result<()> {
    let id = meeting(conn, &info.meeting)?;
    let day = RaceDay { date: key.date, day_no: info.day_no, final_race_no: info.final_race_no };
    race_day(conn, key.place.into(), id, &day)?;
    let (b, s) = (&info.before, &info.at_start);
    conn.prepare_cached(
        "UPDATE races SET race_name = ?2, class_code = ?3, distance_m = ?4, start_time = ?5, vote_close_time = ?6,
            pre_weather = ?7, pre_temp = ?8, pre_humid = ?9, pre_road_temp = ?10, pre_situation = ?11,
            race_weather = ?12, race_temp = ?13, race_humid = ?14, race_road_temp = ?15, race_situation = ?16
          WHERE race_id = ?1",
    )?
    .execute(params![
        key.id(),
        info.race_name,
        info.class_code,
        info.distance_m,
        info.start_time,
        info.vote_close_time,
        b.weather,
        b.temp,
        b.humid,
        b.road_temp,
        b.situation,
        s.weather,
        s.temp,
        s.humid,
        s.road_temp,
        s.situation
    ])?;
    Ok(())
}

/// 選手一覧を同期していなくても名前で探せるように、出走表と結果からも登録する
fn player(conn: &Connection, p: &Player) -> Result<()> {
    conn.prepare_cached(
        "INSERT INTO players (player_code, name, kana, home_place_code, graduation, retired)
         VALUES (?1, ?2, ?3, ?4, ?5, COALESCE(?6, 0))
         ON CONFLICT (player_code) DO UPDATE SET
            name            = excluded.name,
            kana            = COALESCE(excluded.kana, kana),
            home_place_code = COALESCE(excluded.home_place_code, home_place_code),
            graduation      = COALESCE(excluded.graduation, graduation),
            retired         = COALESCE(?6, retired)",
    )?
    .execute((&p.code, &p.name, &p.kana, p.home_place_code, &p.graduation, p.retired))?;
    Ok(())
}

fn program(conn: &Connection, key: &RaceKey, p: &Program) -> Result<()> {
    let id = key.id();
    conn.prepare_cached("DELETE FROM entries WHERE race_id = ?1")?.execute([id])?;
    for e in &p.entries {
        player(conn, &e.player)?;
        conn.prepare_cached(
            "INSERT INTO entries (race_id, car_no, player_code, age, rank, handicap_m, bike_class, bike_name,
                trial_ms, trial_retry_code, absent)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?
        .execute(params![
            id,
            e.car_no,
            e.player.code,
            e.age,
            e.rank,
            e.handicap_m,
            e.bike_class,
            e.bike_name,
            e.trial_ms,
            e.trial_retry_code,
            e.absent
        ])?;
    }
    for r in &p.past_runs {
        conn.prepare_cached(
            "INSERT OR REPLACE INTO past_runs (player_code, race_id, finish_order, accident_name, class_code,
                situation, race_ms, trial_ms, st_ms, voided)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?
        .execute(params![
            r.player_code,
            r.race.id(),
            r.finish_order,
            r.accident_name,
            r.class_code,
            r.situation,
            r.race_ms,
            r.trial_ms,
            r.st_ms,
            r.voided
        ])?;
    }
    Ok(())
}

fn race_result(conn: &Connection, key: &RaceKey, result: &RaceResult) -> Result<()> {
    let id = key.id();
    for table in ["results", "lap_positions", "payouts"] {
        conn.prepare_cached(&format!("DELETE FROM {table} WHERE race_id = ?1"))?.execute([id])?;
    }
    conn.prepare_cached("UPDATE races SET voided = ?2 WHERE race_id = ?1")?.execute((id, result.voided()))?;
    for r in &result.rows {
        player(conn, &r.player)?;
        conn.prepare_cached(
            "INSERT INTO results (race_id, car_no, player_code, finish_order, api_order, accident_code,
                accident_name, foul_code, race_ms, st_ms, warned)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?
        .execute(params![
            id,
            r.car_no,
            r.player.code,
            r.finish_order,
            r.api_order,
            r.accident_code,
            r.accident_name,
            r.foul_code,
            r.race_ms,
            r.st_ms,
            r.warned
        ])?;
    }
    for l in &result.laps {
        conn.prepare_cached(
            "INSERT OR REPLACE INTO lap_positions (race_id, lap_no, car_no, rank) VALUES (?1, ?2, ?3, ?4)",
        )?
        .execute((id, l.lap_no, l.car_no, l.rank))?;
    }
    for p in &result.payouts {
        conn.prepare_cached(
            "INSERT INTO payouts (race_id, bet_type, seq, combo, finish_order, refund_yen, popularity, votes,
                type_code, type_name)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        )?
        .execute(params![
            id,
            p.bet_type,
            p.seq,
            p.combo,
            p.finish_order,
            p.refund_yen,
            p.popularity,
            p.votes,
            p.type_code,
            p.type_name
        ])?;
    }
    Ok(())
}

fn odds(conn: &Connection, key: &RaceKey, odds: &Odds, fetched_at: &str, raw_id: i64) -> Result<()> {
    let id = key.id();
    conn.prepare_cached(
        "INSERT INTO odds_snapshots (race_id, fetched_at, raw_id) VALUES (?1, ?2, ?3)
         ON CONFLICT (race_id, fetched_at) DO UPDATE SET raw_id = excluded.raw_id",
    )?
    .execute((id, fetched_at, raw_id))?;
    for w in &odds.win {
        conn.prepare_cached(
            "INSERT OR REPLACE INTO win_odds (race_id, fetched_at, car_no, win, place_min, place_max)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?
        .execute((id, fetched_at, w.car_no, w.win, w.place_min, w.place_max))?;
    }
    Ok(())
}
