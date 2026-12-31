use crate::clock::stamp;
use crate::{Store, StoreError, raw};
use jiff::Span;
use jiff::civil::{DateTime, Time};
use parse::{BetType, Parsed, RaceKey, Resource};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Weather {
    pub weather: Option<String>,
    pub temp: Option<f64>,
    pub humid: Option<f64>,
    pub road_temp: Option<f64>,
    pub situation: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EntryRow {
    pub car_no: i64,
    pub player_code: String,
    pub player_name: String,
    pub age: Option<i64>,
    pub rank: Option<String>,
    pub handicap_m: Option<i64>,
    pub bike_class: Option<i64>,
    pub bike_name: Option<String>,
    pub graduation: Option<String>,
    pub home_place: Option<i64>,
    pub trial_ms: Option<i64>,
    pub absent: bool,
    pub form: Option<EntryForm>,
}

/// 2連対率と、その元になった数
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct FormShare {
    pub rate2: f64,
    pub hits: i64,
    pub runs: i64,
}

/// 出走表に付いてくる近況。レース当日の値で、率は公式の値そのまま
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct EntryForm {
    /// 同じ日に乗る、ほかのレース
    pub other_races: Vec<i64>,
    /// 近10走の1着、2着、3着、着外の数
    pub last10: Option<[i64; 4]>,
    pub last10_rate2: Option<f64>,
    pub last10_rate3: Option<f64>,
    /// ここから `gap_ms` までは近90日。ST のほかは良走路だけ
    pub st_ms: Option<i64>,
    pub trial_ms: Option<i64>,
    pub race_ms: Option<i64>,
    pub best_ms: Option<i64>,
    pub best_place: Option<String>,
    /// 試走偏差。平均競走と平均試走の差
    pub gap_ms: Option<i64>,
    /// 近180日の、良走路と湿走路
    pub good: Option<FormShare>,
    pub wet: Option<FormShare>,
    pub year_wins: Option<i64>,
    pub year_finals: Option<i64>,
    /// ここからは通算。`places` は1着、2着、3着の数
    pub wins: Option<i64>,
    pub places: Option<[i64; 3]>,
    pub rate1: Option<f64>,
    pub rate2: Option<f64>,
    pub rate3: Option<f64>,
}

impl From<parse::Form> for EntryForm {
    fn from(f: parse::Form) -> Self {
        let share = |s: parse::Share| FormShare { rate2: s.rate2, hits: s.hits, runs: s.runs };
        Self {
            other_races: f.other_races,
            last10: f.last10,
            last10_rate2: f.last10_rate2,
            last10_rate3: f.last10_rate3,
            st_ms: f.st_ms,
            trial_ms: f.trial_ms,
            race_ms: f.race_ms,
            best_ms: f.best_ms,
            best_place: f.best_place,
            gap_ms: f.gap_ms,
            good: f.good.map(share),
            wet: f.wet.map(share),
            year_wins: f.year_wins,
            year_finals: f.year_finals,
            wins: f.wins,
            places: f.places,
            rate1: f.rate1,
            rate2: f.rate2,
            rate3: f.rate3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct ResultView {
    /// 事故・失格・欠車は `None`
    pub finish_order: Option<i64>,
    pub car_no: i64,
    pub player_code: String,
    pub player_name: String,
    pub bike_name: Option<String>,
    pub handicap_m: Option<i64>,
    pub trial_ms: Option<i64>,
    pub race_ms: Option<i64>,
    pub st_ms: Option<i64>,
    pub accident_name: Option<String>,
    pub foul_code: Option<String>,
}

/// 1台の、周回ごとの順位
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LapLine {
    pub car_no: i64,
    /// 1周目から順に並び、最後はゴール線の通過順。順位のない周は `None`
    pub ranks: Vec<Option<i64>>,
}

/// 同じレースに乗る2人の、これまでの対戦。`car_no` の選手から見た回数
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Versus {
    pub car_no: i64,
    pub other: i64,
    pub ahead: i64,
    pub behind: i64,
    pub tied: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct PayoutRow {
    pub bet_type: String,
    pub combo: Option<String>,
    pub finish_order: Option<i64>,
    pub refund_yen: Option<i64>,
    pub popularity: Option<i64>,
    pub votes: Option<i64>,
    pub type_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsRow {
    pub cars: Vec<i64>,
    /// 票がないときは `None`。幅のない賭式では `low` と `high` が同じ
    pub low: Option<f64>,
    pub high: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Sales {
    pub bet_type: &'static str,
    /// 売れた票数
    pub votes: Option<i64>,
    /// 人気順。票のない買い目は最後
    pub odds: Vec<OddsRow>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsView {
    /// この内容を最後に確かめた時刻
    pub checked_at: String,
    pub bets: Vec<Sales>,
}

/// オッズを確かめた時点
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsPoint {
    pub at: String,
    /// 最初の時点からの秒数
    pub elapsed_s: i64,
    /// 投票を締め切った後か。もう動かないので、最後の1つだけを残す
    pub closed: bool,
}

/// 1台の単勝オッズ。`win` の並びは `OddsHistory::points` と同じで、票がなければ `None`
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsLine {
    pub car_no: i64,
    pub win: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsHistory {
    pub points: Vec<OddsPoint>,
    pub cars: Vec<OddsLine>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RaceDetail {
    pub race_name: Option<String>,
    pub distance_m: Option<i64>,
    pub start_time: Option<String>,
    pub vote_close_time: Option<String>,
    /// 発表時点
    pub before: Weather,
    /// 発走時点
    pub at_start: Weather,
    pub entries: Vec<EntryRow>,
    /// 前に対戦したことのある組だけ
    pub versus: Vec<Versus>,
    pub results: Vec<ResultView>,
    /// ゴールの順。周回の順位がなければ空
    pub laps: Vec<LapLine>,
    pub payouts: Vec<PayoutRow>,
    pub odds: Option<OddsView>,
    pub odds_history: OddsHistory,
    pub memo: Option<String>,
}

impl Store {
    pub fn race(&self, race: &RaceKey) -> Result<Option<RaceDetail>, StoreError> {
        let detail = self
            .conn
            .prepare_cached(
                "SELECT race_name, distance_m, start_time, vote_close_time,
                        pre_weather, pre_temp, pre_humid, pre_road_temp, pre_situation,
                        race_weather, race_temp, race_humid, race_road_temp, race_situation
                   FROM races WHERE race_id = ?1",
            )?
            .query_row([race.id()], |r| {
                let weather = |from: usize| -> rusqlite::Result<Weather> {
                    let weather: Option<String> = r.get(from)?;
                    let situation: Option<i64> = r.get(from + 4)?;
                    Ok(Weather {
                        // 天候もまだなら、0 は「良」ではなく未発表かもしれない
                        situation: situation.filter(|code| *code != 0 || weather.is_some()),
                        weather,
                        temp: r.get(from + 1)?,
                        humid: r.get(from + 2)?,
                        road_temp: r.get(from + 3)?,
                    })
                };
                Ok(RaceDetail {
                    race_name: r.get(0)?,
                    distance_m: r.get(1)?,
                    start_time: r.get(2)?,
                    vote_close_time: r.get(3)?,
                    before: weather(4)?,
                    at_start: weather(9)?,
                    entries: Vec::new(),
                    versus: Vec::new(),
                    results: Vec::new(),
                    laps: Vec::new(),
                    payouts: Vec::new(),
                    odds: None,
                    odds_history: OddsHistory::default(),
                    memo: None,
                })
            })
            .optional()?;
        let Some(mut detail) = detail else { return Ok(None) };
        detail.entries = self.entries(race)?;
        detail.versus = self.versus(race)?;
        detail.results = self.results(race)?;
        detail.laps = self.laps(race)?;
        detail.payouts = self.payouts(race)?;
        detail.odds = self.odds(race)?;
        let close = detail.vote_close_time.as_ref().or(detail.start_time.as_ref());
        detail.odds_history = self.odds_history(race, close.and_then(|t| t.parse().ok()))?;
        detail.memo = self.memo(race)?;
        Ok(Some(detail))
    }

    fn entries(&self, race: &RaceKey) -> Result<Vec<EntryRow>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.car_no, e.player_code, p.name, e.age, e.rank, e.handicap_m, e.bike_class, e.bike_name,
                    p.graduation, p.home_place_code, e.trial_ms, e.absent
               FROM entries e JOIN players p USING (player_code) WHERE e.race_id = ?1 ORDER BY e.car_no",
        )?;
        let rows = stmt.query_map([race.id()], |r| {
            Ok(EntryRow {
                car_no: r.get(0)?,
                player_code: r.get(1)?,
                player_name: r.get(2)?,
                age: r.get(3)?,
                rank: r.get(4)?,
                handicap_m: r.get(5)?,
                bike_class: r.get(6)?,
                bike_name: r.get(7)?,
                graduation: r.get(8)?,
                home_place: r.get(9)?,
                trial_ms: r.get(10)?,
                absent: r.get(11)?,
                form: None,
            })
        })?;
        let mut entries: Vec<EntryRow> = rows.collect::<Result<_, _>>()?;
        for form in self.forms(race)? {
            if let Some(entry) = entries.iter_mut().find(|e| e.car_no == form.car_no) {
                entry.form = Some(form.into());
            }
        }
        Ok(entries)
    }

    /// 出走する選手どうしの、このレースより前の先着の回数。2人とも完走したレースだけを数える。
    /// 事故や不成立では、どちらが速かったか分からない
    fn versus(&self, race: &RaceKey) -> Result<Vec<Versus>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "WITH runs AS MATERIALIZED (
                 SELECT e.car_no, r.race_id, r.finish_order
                   FROM entries e JOIN player_runs r USING (player_code)
                  WHERE e.race_id = ?1 AND r.race_id < ?1 AND r.finish_order IS NOT NULL)
             SELECT a.car_no, b.car_no,
                    COUNT(*) FILTER (WHERE a.finish_order < b.finish_order),
                    COUNT(*) FILTER (WHERE a.finish_order > b.finish_order),
                    COUNT(*) FILTER (WHERE a.finish_order = b.finish_order)
               FROM runs a JOIN runs b ON b.race_id = a.race_id AND b.car_no <> a.car_no
              GROUP BY 1, 2 ORDER BY 1, 2",
        )?;
        let rows = stmt.query_map([race.id()], |r| {
            Ok(Versus {
                car_no: r.get(0)?,
                other: r.get(1)?,
                ahead: r.get(2)?,
                behind: r.get(3)?,
                tied: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 近況は表に残していないので、出走表の表と同じ原本から読む
    fn forms(&self, race: &RaceKey) -> Result<Vec<parse::Form>, StoreError> {
        let body: Option<Vec<u8>> = self
            .conn
            .prepare_cached(
                "SELECT r.body_z FROM resource_state s JOIN raw_responses r USING (raw_id) WHERE s.resource = ?1",
            )?
            .query_row([Resource::Program(*race).to_string()], |r| r.get(0))
            .optional()?;
        Ok(match body {
            Some(z) => parse::recent_form(&raw::unpack(&z)?),
            None => Vec::new(),
        })
    }

    /// 着順。着のない選手(事故・欠車)は最後
    fn results(&self, race: &RaceKey) -> Result<Vec<ResultView>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT x.finish_order, x.car_no, x.player_code, p.name, e.bike_name, e.handicap_m, e.trial_ms,
                    x.race_ms, x.st_ms, x.accident_name, x.foul_code
               FROM results x JOIN players p USING (player_code)
               LEFT JOIN entries e ON e.race_id = x.race_id AND e.car_no = x.car_no
              WHERE x.race_id = ?1 ORDER BY x.finish_order IS NULL, x.finish_order, x.car_no",
        )?;
        let rows = stmt.query_map([race.id()], |r| {
            Ok(ResultView {
                finish_order: r.get(0)?,
                car_no: r.get(1)?,
                player_code: r.get(2)?,
                player_name: r.get(3)?,
                bike_name: r.get(4)?,
                handicap_m: r.get(5)?,
                trial_ms: r.get(6)?,
                race_ms: r.get(7)?,
                st_ms: r.get(8)?,
                accident_name: r.get(9)?,
                foul_code: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn laps(&self, race: &RaceKey) -> Result<Vec<LapLine>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT car_no, lap_no, rank, MAX(lap_no) OVER () FROM lap_positions
              WHERE race_id = ?1 AND lap_no BETWEEN 1 AND 99 AND rank >= 1 ORDER BY car_no",
        )?;
        let mut rows = stmt.query([race.id()])?;
        let mut lines: Vec<LapLine> = Vec::new();
        while let Some(r) = rows.next()? {
            let car_no = r.get(0)?;
            if lines.last().is_none_or(|l| l.car_no != car_no) {
                lines.push(LapLine { car_no, ranks: vec![None; usize::from(r.get::<_, u8>(3)?)] });
            }
            if let Some(line) = lines.last_mut() {
                line.ranks[usize::from(r.get::<_, u8>(1)?) - 1] = Some(r.get(2)?);
            }
        }
        // 途中で消えた車は、長く走った順に後ろへ置く
        lines.sort_by_key(|l| {
            let last = l.ranks.iter().rposition(Option::is_some);
            (Reverse(last), last.and_then(|i| l.ranks[i]))
        });
        Ok(lines)
    }

    fn payouts(&self, race: &RaceKey) -> Result<Vec<PayoutRow>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT bet_type, combo, finish_order, refund_yen, popularity, votes, type_name
               FROM payouts WHERE race_id = ?1 ORDER BY bet_type, seq",
        )?;
        let mut rows = stmt
            .query_map([race.id()], |r| {
                Ok(PayoutRow {
                    bet_type: r.get(0)?,
                    combo: r.get(1)?,
                    finish_order: r.get(2)?,
                    refund_yen: r.get(3)?,
                    popularity: r.get(4)?,
                    votes: r.get(5)?,
                    type_name: r.get(6)?,
                })
            })?
            .collect::<Result<Vec<_>, _>>()?;
        // 単勝から順に。知らない賭式は最後
        rows.sort_by_key(|p| BetType::ALL.iter().position(|b| b.code() == p.bet_type).unwrap_or(usize::MAX));
        Ok(rows)
    }

    /// 最後に取ったオッズ。全部の組は原本にしかないので、ここで展開する
    fn odds(&self, race: &RaceKey) -> Result<Option<OddsView>, StoreError> {
        let row: Option<(Vec<u8>, String)> = self
            .conn
            .prepare_cached(
                "SELECT r.body_z, r.last_seen_at FROM odds_snapshots o JOIN raw_responses r USING (raw_id)
                  WHERE o.race_id = ?1 ORDER BY o.fetched_at DESC LIMIT 1",
            )?
            .query_row([race.id()], |r| Ok((r.get(0)?, r.get(1)?)))
            .optional()?;
        let Some((body, checked_at)) = row else { return Ok(None) };
        let Parsed::Odds(odds) = parse::parse(&Resource::Odds(*race), &raw::unpack(&body)?)? else {
            return Ok(None);
        };
        let mut bets: Vec<Sales> = BetType::ALL
            .into_iter()
            .map(|b| Sales {
                bet_type: b.code(),
                votes: odds.sales.iter().find(|(s, _)| *s == b).map(|(_, n)| *n),
                odds: Vec::new(),
            })
            .collect();
        for c in odds.combos {
            let bet = bets.iter_mut().find(|b| b.bet_type == c.bet_type.code());
            bet.into_iter().for_each(|b| {
                b.odds.push(OddsRow { cars: c.cars.clone(), low: c.low, high: c.high });
            });
        }
        bets.retain(|b| !b.odds.is_empty());
        Ok(Some(OddsView { checked_at, bets }))
    }

    /// 単勝オッズの推移。同じ内容を確かめ直したときは原本が増えないので、最後に見た時刻も1つの時点にする
    fn odds_history(&self, race: &RaceKey, close: Option<Time>) -> Result<OddsHistory, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT o.fetched_at, r.last_seen_at FROM odds_snapshots o JOIN raw_responses r USING (raw_id)
              WHERE o.race_id = ?1 ORDER BY o.fetched_at",
        )?;
        let snapshots = stmt
            .query_map([race.id()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?;
        let closed_from = match close {
            Some(time) => race.date.to_datetime(time),
            None => race.date.saturating_add(Span::new().days(1)).to_datetime(Time::midnight()),
        };

        // (時点, 締切後か, 値を持つ取得の時刻)
        let mut points: Vec<(DateTime, bool, &str)> = Vec::new();
        for (fetched_at, last_seen_at) in &snapshots {
            for at in [fetched_at, last_seen_at] {
                let Ok(at) = at.parse::<DateTime>() else { continue };
                if points.last().is_some_and(|(last, ..)| *last >= at) {
                    continue;
                }
                let closed = at >= closed_from;
                if closed && points.last().is_some_and(|(_, closed, _)| *closed) {
                    points.pop();
                }
                points.push((at, closed, fetched_at));
            }
        }
        let Some((first, ..)) = points.first().copied() else { return Ok(OddsHistory::default()) };

        let mut cars: BTreeMap<i64, Vec<Option<f64>>> = BTreeMap::new();
        let mut stmt = self
            .conn
            .prepare_cached("SELECT car_no, win FROM win_odds WHERE race_id = ?1 AND fetched_at = ?2")?;
        for (i, (_, _, fetched_at)) in points.iter().enumerate() {
            let mut rows = stmt.query((race.id(), fetched_at))?;
            while let Some(r) = rows.next()? {
                cars.entry(r.get(0)?).or_insert_with(|| vec![None; points.len()])[i] = r.get(1)?;
            }
        }
        Ok(OddsHistory {
            points: points
                .iter()
                .map(|(at, closed, _)| OddsPoint {
                    at: stamp(*at),
                    elapsed_s: at.duration_since(first).as_secs(),
                    closed: *closed,
                })
                .collect(),
            cars: cars.into_iter().map(|(car_no, win)| OddsLine { car_no, win }).collect(),
        })
    }
}
