use crate::scalar::{finish_order, int, lap_millis, millis, need_array, need_int, text, to_int};
use crate::{ParseError, Player};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct ResultRow {
    pub car_no: i64,
    pub player: Player,
    /// 完走した選手だけ
    pub finish_order: Option<i64>,
    /// API の値そのまま
    pub api_order: Option<i64>,
    pub accident_code: Option<i64>,
    pub accident_name: Option<String>,
    /// スタートの反則
    pub foul_code: Option<String>,
    /// 競走戒告を受けたか
    pub warned: bool,
    pub race_ms: Option<i64>,
    pub st_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LapPosition {
    pub lap_no: i64,
    pub car_no: i64,
    pub rank: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payout {
    pub bet_type: String,
    pub seq: i64,
    pub combo: Option<String>,
    pub finish_order: Option<i64>,
    pub refund_yen: Option<i64>,
    pub popularity: Option<i64>,
    pub votes: Option<i64>,
    pub type_code: Option<i64>,
    pub type_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RaceResult {
    pub rows: Vec<ResultRow>,
    pub laps: Vec<LapPosition>,
    pub payouts: Vec<Payout>,
}

impl RaceResult {
    /// レースが不成立か。どの賭式も不成立になる。中止のレースも、結果の応答では「不成立」
    pub fn voided(&self) -> bool {
        !self.payouts.is_empty() && self.payouts.iter().all(|p| p.type_name.as_deref() == Some("不成立"))
    }
}

pub(crate) fn parse(body: &Value) -> Result<RaceResult, ParseError> {
    let warned: Vec<i64> = body
        .get("warningPlayerList")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| int(p, "carNo"))
        .collect();
    let rows = need_array(body, "raceResult")?
        .iter()
        .map(|r| {
            let api_order = int(r, "order");
            let car_no = need_int(r, "carNo")?;
            Ok(ResultRow {
                car_no,
                player: Player::from_value(r)?,
                finish_order: finish_order(api_order),
                api_order,
                accident_code: int(r, "accidentCode"),
                accident_name: text(r, "accidentName"),
                foul_code: text(r, "foulCode"),
                warned: warned.contains(&car_no),
                race_ms: lap_millis(r, "raceTime"),
                st_ms: millis(r, "st"),
            })
        })
        .collect::<Result<_, ParseError>>()?;
    Ok(RaceResult { rows, laps: laps(body), payouts: payouts(body) })
}

fn laps(body: &Value) -> Vec<LapPosition> {
    let mut out = Vec::new();
    for lap in body.get("grandNoteList").and_then(Value::as_array).into_iter().flatten() {
        let Some(lap_no) = int(lap, "lapNo") else { continue };
        for pos in lap.get("rankList").and_then(Value::as_array).into_iter().flatten() {
            // 落車した車は途中から空欄になる
            if let (Some(car_no), Some(rank)) = (int(pos, "carNo"), int(pos, "rank")) {
                out.push(LapPosition { lap_no, car_no, rank });
            }
        }
    }
    out
}

fn payouts(body: &Value) -> Vec<Payout> {
    let mut out = Vec::new();
    for (bet_type, group) in body.get("refundInfo").and_then(Value::as_object).into_iter().flatten() {
        // "absent" だけは配列で、買い目の払戻ではない
        let Some(list) = group.get("list").and_then(Value::as_array) else { continue };
        for (seq, item) in (0..).zip(list) {
            let cars: Vec<String> = ["carNo", "1thCarNo", "2thCarNo", "3thCarNo"]
                .iter()
                .filter_map(|k| item.get(*k).and_then(to_int))
                // 不成立の賭式には、買い目がない代わりに 0 が入っている
                .filter(|n| *n > 0)
                .map(|n| n.to_string())
                .collect();
            out.push(Payout {
                bet_type: bet_type.clone(),
                seq,
                combo: (!cars.is_empty()).then(|| cars.join("-")),
                finish_order: int(item, "order"),
                refund_yen: int(item, "refund"),
                popularity: int(item, "pop").filter(|n| *n > 0),
                votes: int(item, "refundVotes"),
                type_code: int(group, "typeCode"),
                type_name: text(group, "typeName"),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use serde_json::json;

    #[test]
    fn reads_rows_laps_and_payouts() {
        let r = parse(&fixtures::result(&fixtures::key(1))).unwrap();
        assert_eq!((r.rows.len(), r.laps.len(), r.payouts.len()), (8, 56, 11));
        let trifecta = r.payouts.iter().find(|p| p.bet_type == "rt3").unwrap();
        assert_eq!((trifecta.combo.as_deref(), trifecta.votes), (Some("4-5-7"), Some(3639)));
    }

    #[test]
    fn accident_has_no_finish_order() {
        let mut body = fixtures::result(&fixtures::key(1));
        fixtures::add_accident(&mut body, 7);
        let row = parse(&body).unwrap().rows.pop().unwrap();
        assert_eq!((row.finish_order, row.api_order, row.race_ms), (None, Some(9), None));
        assert_eq!(row.accident_name.as_deref(), Some("落車"));
    }

    #[test]
    fn riders_warned_for_the_race_are_marked() {
        let mut body = fixtures::result(&fixtures::key(1));
        let warned = |body: &Value| -> Vec<i64> {
            parse(body).unwrap().rows.iter().filter(|r| r.warned).map(|r| r.car_no).collect()
        };
        assert!(warned(&body).is_empty());
        fixtures::add_warning(&mut body, 7);
        // 試走での注意は、公式の結果のページにも出ていない
        body["trialWarningPlayerList"] = json!([{"carNo": 2, "playerName": "架空　二郎"}]);
        assert_eq!(warned(&body), [7]);
    }

    #[test]
    fn a_race_that_did_not_stand_has_no_places_and_no_payouts() {
        let mut body = fixtures::result(&fixtures::key(1));
        assert!(!parse(&body).unwrap().voided());
        fixtures::add_accident(&mut body, 7);
        // 1つの賭式だけが不成立でも、レースは成立している
        let one = body["refundInfo"]["rt3"].clone();
        body["refundInfo"]["rt3"] = json!({"typeCode": 3, "typeName": "不成立", "list": [{"1thCarNo": 0}]});
        assert!(!parse(&body).unwrap().voided());
        body["refundInfo"]["rt3"] = one;

        fixtures::make_void(&mut body);
        let r = parse(&body).unwrap();
        assert!(r.voided());
        assert!(r.rows.iter().all(|row| row.finish_order.is_none() && row.race_ms.is_none()));
        assert_eq!(r.rows[7].accident_name.as_deref(), Some("落車"));
        assert_eq!(r.payouts.len(), 7);
        for p in &r.payouts {
            assert_eq!((&p.combo, p.popularity, p.refund_yen), (&None, None, None), "{}", p.bet_type);
        }
    }

    #[test]
    fn not_run_yet_is_empty_not_an_error() {
        let r = parse(&json!({"raceResult": [], "grandNoteList": [], "refundInfo": []})).unwrap();
        assert!(r.rows.is_empty() && r.payouts.is_empty());
    }
}
