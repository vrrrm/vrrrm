use crate::ParseError;
use crate::scalar::to_real;
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BetType {
    Win,
    Place,
    Exacta,
    Quinella,
    Trifecta,
    Trio,
    Wide,
}

impl BetType {
    pub const ALL: [BetType; 7] = [
        BetType::Win,
        BetType::Place,
        BetType::Exacta,
        BetType::Quinella,
        BetType::Trifecta,
        BetType::Trio,
        BetType::Wide,
    ];

    /// API での名前
    pub fn code(self) -> &'static str {
        match self {
            BetType::Win => "tns",
            BetType::Place => "fns",
            BetType::Exacta => "rtw",
            BetType::Quinella => "rfw",
            BetType::Trifecta => "rt3",
            BetType::Trio => "rf3",
            BetType::Wide => "wid",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            BetType::Win => "単勝",
            BetType::Place => "複勝",
            BetType::Exacta => "2連単",
            BetType::Quinella => "2連複",
            BetType::Trifecta => "3連単",
            BetType::Trio => "3連複",
            BetType::Wide => "ワイド",
        }
    }

    /// 着順どおりに当てる賭式か
    pub fn is_ordered(self) -> bool {
        matches!(self, BetType::Exacta | BetType::Trifecta)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct WinOdds {
    pub car_no: i64,
    pub win: Option<f64>,
    pub place_min: Option<f64>,
    pub place_max: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ComboOdds {
    pub bet_type: BetType,
    pub cars: Vec<i64>,
    /// 票がないときは `None`。幅のない賭式では `low` と `high` が同じ
    pub low: Option<f64>,
    pub high: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Odds {
    pub win: Vec<WinOdds>,
    /// 賭式ごとに人気順。票のない買い目は最後
    pub combos: Vec<ComboOdds>,
}

pub(crate) fn parse(body: &Value) -> Result<Odds, ParseError> {
    if !BetType::ALL.iter().any(|b| body.get(list_key(*b)).is_some()) {
        return Err(ParseError::Missing("オッズの一覧"));
    }
    let mut combos = Vec::new();
    for bet_type in BetType::ALL {
        let mut found = BTreeMap::new();
        if let Some(list) = body.get(list_key(bet_type)) {
            collect(bet_type, list, &mut Vec::new(), &mut found);
        }
        let mut group: Vec<ComboOdds> = found.into_values().collect();
        group.sort_by(|a, b| popularity(a).total_cmp(&popularity(b)));
        combos.extend(group);
    }

    let mut win: BTreeMap<i64, WinOdds> = BTreeMap::new();
    for c in &combos {
        let [car_no] = c.cars[..] else { continue };
        let row =
            win.entry(car_no).or_insert(WinOdds { car_no, win: None, place_min: None, place_max: None });
        match c.bet_type {
            BetType::Win => row.win = c.low,
            _ => (row.place_min, row.place_max) = (c.low, c.high),
        }
    }
    Ok(Odds { win: win.into_values().collect(), combos })
}

fn list_key(bet_type: BetType) -> String {
    format!("{}OddsList", bet_type.code())
}

fn popularity(c: &ComboOdds) -> f64 {
    c.low.or(c.high).unwrap_or(f64::INFINITY)
}

/// 0.0 は「票がない」という意味
fn sold(v: Option<&Value>) -> Option<f64> {
    v.and_then(to_real).filter(|o| *o > 0.0)
}

/// `{"1": {"2": {"3": "12.3"}}}` のような入れ子をたどる
fn collect(bet_type: BetType, node: &Value, path: &mut Vec<i64>, out: &mut BTreeMap<Vec<i64>, ComboOdds>) {
    let (low, high) = match node {
        Value::Object(map) if map.contains_key("min") || map.contains_key("max") => {
            (sold(map.get("min")), sold(map.get("max")))
        }
        Value::Object(map) => {
            for (car, child) in map {
                let Ok(car) = car.parse() else { continue };
                path.push(car);
                collect(bet_type, child, path, out);
                path.pop();
            }
            return;
        }
        Value::String(_) | Value::Number(_) => (sold(Some(node)), sold(Some(node))),
        _ => return,
    };
    if path.is_empty() {
        return;
    }
    let mut cars = path.clone();
    if !bet_type.is_ordered() {
        cars.sort_unstable();
    }
    out.insert(cars.clone(), ComboOdds { bet_type, cars, low, high });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use serde_json::json;

    #[test]
    fn every_combination_is_read_once() {
        let odds = parse(&fixtures::odds()).unwrap();
        let count = |b| odds.combos.iter().filter(|c| c.bet_type == b).count();
        assert_eq!(BetType::ALL.map(count), [8, 8, 56, 28, 336, 56, 28]);
        assert_eq!(odds.win.len(), 8);
    }

    #[test]
    fn unsold_combination_is_never_the_favourite() {
        let body = json!({"tnsOddsList": {"1": "0.0", "2": "5.1", "3": "1.4"}});
        let odds = parse(&body).unwrap();
        let order: Vec<_> = odds.combos.iter().map(|c| (c.cars[0], c.low)).collect();
        assert_eq!(order, [(3, Some(1.4)), (2, Some(5.1)), (1, None)]);
    }

    #[test]
    fn unordered_bets_share_one_key() {
        let body = json!({
            "rfwOddsList": {"4": {"1": "85.2"}, "1": {"4": "85.2"}},
            "rtwOddsList": {"4": {"1": "9.0"}, "1": {"4": "8.0"}},
            "widOddsList": {"4": {"1": {"min": "2.5", "max": "3.1"}}}
        });
        let odds = parse(&body).unwrap();
        let cars =
            |b| odds.combos.iter().filter(|c| c.bet_type == b).map(|c| c.cars.clone()).collect::<Vec<_>>();
        assert_eq!(cars(BetType::Quinella), [[1, 4]]);
        assert_eq!(cars(BetType::Exacta), [[1, 4], [4, 1]]);
        let wide = odds.combos.last().unwrap();
        assert_eq!((wide.cars.as_slice(), wide.low, wide.high), (&[1, 4][..], Some(2.5), Some(3.1)));
    }

    #[test]
    fn unknown_shape_is_an_error() {
        assert!(parse(&json!({"statusCode": 1})).is_err());
    }
}
