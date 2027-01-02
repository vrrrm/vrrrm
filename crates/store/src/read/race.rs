use super::times::{RaceTime, moment};
use crate::clock::stamp;
use crate::policy::PARTIAL_RESULT;
use crate::{Store, StoreError, raw};
use jiff::Span;
use jiff::civil::{DateTime, Time};
use parse::{BetType, Parsed, RaceKey, Resource};
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;

/// 欠車か(`e` は `entries`)。不成立のレースでは、走った選手も含めて全員に同じ印が付くので、欠車とみなさない
pub(super) const ABSENT: &str =
    "(e.absent AND EXISTS (SELECT 1 FROM entries o WHERE o.race_id = e.race_id AND NOT o.absent))";
/// 再試走のタイムか(`e` は `entries`)。公式の結果のページで「再」と付くのは、コードが 1 の車。欠車は 5
pub(super) const RETRIAL: &str = "COALESCE(e.trial_retry_code = 1, 0)";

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
    /// `trial_ms` が再試走のタイムか
    pub retrial: bool,
    pub absent: bool,
    pub form: Option<EntryForm>,
    /// この開催の、このレースより前の走。古い順
    pub meeting: Vec<MeetingRun>,
    pub favorite: bool,
    /// 選手に付けたメモ。レースのメモとは別のもの
    pub player_memo: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct MeetingRun {
    pub date: String,
    pub race_no: i64,
    pub finish_order: Option<i64>,
    pub accident_name: Option<String>,
    /// レースが不成立か。中止を含む
    pub voided: bool,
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
    /// スタートの反則
    pub foul_code: Option<String>,
    /// 競走戒告を受けたか
    pub warned: bool,
    pub retrial: bool,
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

/// 1つの買い目のオッズ。`low` と `high` の並びは `OddsHistory::points` と同じで、票がなければ `None`。
/// 幅のない賭式では、どちらも同じ
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsLine {
    pub cars: Vec<i64>,
    pub low: Vec<Option<f64>>,
    pub high: Vec<Option<f64>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct OddsHistory {
    pub points: Vec<OddsPoint>,
    pub lines: Vec<OddsLine>,
}

/// オッズを確かめた時点と、その値を持つ取得の時刻
struct Moment {
    at: DateTime,
    closed: bool,
    fetched_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RaceDetail {
    pub race_name: Option<String>,
    pub distance_m: Option<i64>,
    pub start_time: Option<String>,
    pub vote_close_time: Option<String>,
    /// 発走と締切の時刻を確かめたとき
    pub times_checked_at: Option<String>,
    /// レース情報を取ったときの、場の最新の値。走り終えた後に取れば、発走時より後の値になる
    pub before: Weather,
    /// `before` を確かめたとき
    pub before_checked_at: Option<String>,
    /// 発走時点
    pub at_start: Weather,
    pub entries: Vec<EntryRow>,
    /// 前に対戦したことのある組だけ
    pub versus: Vec<Versus>,
    pub results: Vec<ResultView>,
    /// 結果がまだ途中か。上位だけで、タイムが入っていないことがある
    pub partial: bool,
    /// 不成立か。中止を含む。着順がなく、周回の順位と払戻も出さない
    pub voided: bool,
    /// ゴールの順。周回の順位がなければ空
    pub laps: Vec<LapLine>,
    pub payouts: Vec<PayoutRow>,
    pub odds: Option<OddsView>,
    /// 単勝の推移。ほかの賭式は `Store::odds_history` で読む
    pub odds_history: OddsHistory,
    pub memo: Option<String>,
}

impl Store {
    pub fn race(&self, race: &RaceKey) -> Result<Option<RaceDetail>, StoreError> {
        let detail = self
            .conn
            .prepare_cached(&format!(
                "SELECT race_name, distance_m, {PARTIAL_RESULT},
                        pre_weather, pre_temp, pre_humid, pre_road_temp, pre_situation,
                        race_weather, race_temp, race_humid, race_road_temp, race_situation,
                        (SELECT checked_at FROM resource_state WHERE resource = ?2), voided
                   FROM races r WHERE race_id = ?1"
            ))?
            .query_row((race.id(), Resource::Info(*race).to_string()), |r| {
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
                    partial: r.get(2)?,
                    voided: r.get(14)?,
                    start_time: None,
                    vote_close_time: None,
                    times_checked_at: None,
                    before: weather(3)?,
                    before_checked_at: r.get(13)?,
                    at_start: weather(8)?,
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
        if !detail.voided {
            detail.laps = self.laps(race)?;
            detail.payouts = self.payouts(race.id(), None, None)?;
        }
        detail.odds = self.odds(race)?;
        if let Some(time) = self.race_time(race)? {
            (detail.start_time, detail.vote_close_time) = (time.start, time.close);
            detail.times_checked_at = time.checked_at;
        }
        detail.odds_history = self.odds_history(race, BetType::Win)?;
        detail.memo = self.memo(race)?;
        Ok(Some(detail))
    }

    fn entries(&self, race: &RaceKey) -> Result<Vec<EntryRow>, StoreError> {
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT e.car_no, e.player_code, p.name, e.age, e.rank, e.handicap_m, e.bike_class, e.bike_name,
                    p.graduation, p.home_place_code, e.trial_ms, {ABSENT}, {RETRIAL},
                    f.player_code IS NOT NULL, m.memo
               FROM entries e JOIN players p USING (player_code)
               LEFT JOIN user_favorites f USING (player_code)
               LEFT JOIN user_player_memos m USING (player_code)
              WHERE e.race_id = ?1 ORDER BY e.car_no"
        ))?;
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
                retrial: r.get(12)?,
                form: None,
                meeting: Vec::new(),
                favorite: r.get(13)?,
                player_memo: r.get(14)?,
            })
        })?;
        let mut entries: Vec<EntryRow> = rows.collect::<Result<_, _>>()?;
        for form in self.forms(race)? {
            if let Some(entry) = entries.iter_mut().find(|e| e.car_no == form.car_no) {
                entry.form = Some(form.into());
            }
        }
        for (car_no, run) in self.meeting_runs(race)? {
            if let Some(entry) = entries.iter_mut().find(|e| e.car_no == car_no) {
                entry.meeting.push(run);
            }
        }
        Ok(entries)
    }

    /// 出走する選手の、この開催での走。開催の初日が分からなければ空
    fn meeting_runs(&self, race: &RaceKey) -> Result<Vec<(i64, MeetingRun)>, StoreError> {
        let start: Option<String> = self
            .conn
            .prepare_cached(
                "SELECT m.period_start FROM race_days d JOIN meetings m USING (meeting_id)
                  WHERE d.place_code = ?1 AND d.race_date = ?2",
            )?
            .query_row((race.place, race.date.to_string()), |r| r.get(0))
            .optional()?;
        let Some(start) = start.and_then(|s| s.parse().ok()) else { return Ok(Vec::new()) };
        let first = RaceKey { date: start, race_no: 1, ..*race };
        let mut stmt = self.conn.prepare_cached(
            "SELECT e.car_no, r.race_id, r.finish_order, r.accident_name, r.voided
               FROM entries e JOIN player_runs r USING (player_code)
              WHERE e.race_id = ?1 AND r.race_id >= ?2 AND r.race_id < ?1 AND r.race_id / 100 % 10 = ?3
              ORDER BY e.car_no, r.race_id",
        )?;
        let mut rows = stmt.query((race.id(), first.id(), race.place))?;
        let mut runs = Vec::new();
        while let Some(r) = rows.next()? {
            let key = RaceKey::from_id(r.get(1)?)?;
            runs.push((
                r.get(0)?,
                MeetingRun {
                    date: key.date.to_string(),
                    race_no: key.race_no.into(),
                    finish_order: r.get(2)?,
                    accident_name: r.get(3)?,
                    voided: r.get(4)?,
                },
            ));
        }
        Ok(runs)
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
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT x.finish_order, x.car_no, x.player_code, p.name, e.bike_name, e.handicap_m, e.trial_ms,
                    x.race_ms, x.st_ms, x.accident_name, x.foul_code, x.warned, {RETRIAL}
               FROM results x JOIN players p USING (player_code)
               LEFT JOIN entries e ON e.race_id = x.race_id AND e.car_no = x.car_no
              WHERE x.race_id = ?1 ORDER BY x.finish_order IS NULL, x.finish_order, x.car_no"
        ))?;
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
                warned: r.get(11)?,
                retrial: r.get(12)?,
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

    /// 払戻。`bet` の賭式の、`min` 円以上のものだけ。どちらもなければすべて
    pub(super) fn payouts(
        &self,
        race_id: i64,
        bet: Option<&str>,
        min: Option<i64>,
    ) -> Result<Vec<PayoutRow>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT bet_type, combo, finish_order, refund_yen, popularity, votes, type_name
               FROM payouts WHERE race_id = ?1 AND (?2 IS NULL OR bet_type = ?2) AND (?3 IS NULL OR refund_yen >= ?3)
              ORDER BY bet_type, seq",
        )?;
        let mut rows = stmt
            .query_map((race_id, bet, min), |r| {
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

    fn race_time(&self, race: &RaceKey) -> Result<Option<RaceTime>, StoreError> {
        let times = self.race_times(race.place.into(), race.date, self.hold_today(race.date)?.as_ref())?;
        Ok(times.into_iter().find(|t| t.race_no == i64::from(race.race_no)))
    }

    /// オッズの推移。単勝のほかは表にないので、取ったときの原本をすべて開く
    pub fn odds_history(&self, race: &RaceKey, bet: BetType) -> Result<OddsHistory, StoreError> {
        let moments = self.odds_moments(race)?;
        let Some(first) = moments.first().map(|m| m.at) else { return Ok(OddsHistory::default()) };
        let mut lines: BTreeMap<Vec<i64>, OddsLine> = BTreeMap::new();
        for (i, m) in moments.iter().enumerate() {
            for odds in self.odds_at(race, &m.fetched_at, bet)? {
                let blank = || vec![None; moments.len()];
                let line = lines.entry(odds.cars.clone()).or_insert_with(|| OddsLine {
                    cars: odds.cars,
                    low: blank(),
                    high: blank(),
                });
                (line.low[i], line.high[i]) = (odds.low, odds.high);
            }
        }
        let points = moments.iter().map(|m| OddsPoint {
            at: stamp(m.at),
            elapsed_s: m.at.duration_since(first).as_secs(),
            closed: m.closed,
        });
        Ok(OddsHistory { points: points.collect(), lines: lines.into_values().collect() })
    }

    fn odds_at(&self, race: &RaceKey, fetched_at: &str, bet: BetType) -> Result<Vec<OddsRow>, StoreError> {
        if bet == BetType::Win {
            let mut stmt = self
                .conn
                .prepare_cached("SELECT car_no, win FROM win_odds WHERE race_id = ?1 AND fetched_at = ?2")?;
            let rows = stmt.query_map((race.id(), fetched_at), |r| {
                let win = r.get(1)?;
                Ok(OddsRow { cars: vec![r.get(0)?], low: win, high: win })
            })?;
            return Ok(rows.collect::<Result<_, _>>()?);
        }
        let body: Vec<u8> = self
            .conn
            .prepare_cached(
                "SELECT r.body_z FROM odds_snapshots o JOIN raw_responses r USING (raw_id)
                  WHERE o.race_id = ?1 AND o.fetched_at = ?2",
            )?
            .query_row((race.id(), fetched_at), |r| r.get(0))?;
        let Parsed::Odds(odds) = parse::parse(&Resource::Odds(*race), &raw::unpack(&body)?)? else {
            return Ok(Vec::new());
        };
        let combos = odds.combos.into_iter().filter(|c| c.bet_type == bet);
        Ok(combos.map(|c| OddsRow { cars: c.cars, low: c.low, high: c.high }).collect())
    }

    /// オッズを確かめた時点。同じ内容を確かめ直したときは原本が増えないので、最後に見た時刻も1つの時点にする
    fn odds_moments(&self, race: &RaceKey) -> Result<Vec<Moment>, StoreError> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT o.fetched_at, r.last_seen_at FROM odds_snapshots o JOIN raw_responses r USING (raw_id)
              WHERE o.race_id = ?1 ORDER BY o.fetched_at",
        )?;
        let snapshots = stmt
            .query_map([race.id()], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<Vec<(String, String)>, _>>()?;
        let time = self.race_time(race)?;
        let close = time.and_then(|t| moment(race.date, t.close.or(t.start).as_deref()));
        let next_day = || race.date.saturating_add(Span::new().days(1)).to_datetime(Time::midnight());
        let closed_from = close.unwrap_or_else(next_day);

        let mut moments: Vec<Moment> = Vec::new();
        for (fetched_at, last_seen_at) in &snapshots {
            for at in [fetched_at, last_seen_at] {
                let Ok(at) = at.parse::<DateTime>() else { continue };
                if moments.last().is_some_and(|last| last.at >= at) {
                    continue;
                }
                let closed = at >= closed_from;
                // 締め切った後はもう動かないので、最後の1つだけを残す
                moments.pop_if(|last| closed && last.closed);
                moments.push(Moment { at, closed, fetched_at: fetched_at.clone() });
            }
        }
        Ok(moments)
    }
}
