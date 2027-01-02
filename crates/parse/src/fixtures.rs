//! 架空の応答。実際のデータはリポジトリに入れない。

use crate::RaceKey;
use jiff::civil::date;
use serde_json::{Map, Value, json};

const NAMES: [&str; 8] = [
    "架空　一郎",
    "架空　二郎",
    "架空　三郎",
    "架空　四郎",
    "架空　五郎",
    "架空　六郎",
    "架空　七郎",
    "架空　八郎",
];
/// 1着から順の車番
const FINISH: [usize; 8] = [4, 5, 7, 8, 3, 6, 2, 1];

/// 2026-12-26 伊勢崎
pub fn key(race_no: i64) -> RaceKey {
    RaceKey::new(3, date(2026, 12, 26), race_no).expect("正しいキー")
}

fn code(car: usize) -> String {
    format!("{car:04}")
}

pub fn info(key: &RaceKey) -> Value {
    json!({
        "placeCode": key.place, "raceNo": key.race_no, "gradeCode": 0, "gradeName": "普通開催",
        "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26", "paragraphday": 3,
        "title": "架空開催", "raceName": "架空特別", "distance": 3100,
        "temp": "2.0", "humid": "33.0", "roadtemp": "3.0", "situationCode": 2, "weather": "晴",
        "raceTemp": "5.0", "raceHumid": "36.0", "raceRoadtemp": "9.0", "raceSituationCode": 5, "raceWeather": "曇",
        "classCode": 3, "finalRaceNo": 12, "raceStartTime": "10:56", "telvoteTime": "10:54"
    })
}

fn player(car: usize) -> Value {
    json!({
        "carNo": car, "playerCode": code(car), "playerName": NAMES[car - 1], "retireFlag": 0,
        "placeCode": 3, "graduationCode": "30"
    })
}

fn extend(mut base: Value, more: Value) -> Value {
    let (Value::Object(b), Value::Object(m)) = (&mut base, more) else { unreachable!() };
    b.extend(m);
    base
}

pub fn program(key: &RaceKey) -> Value {
    let past = |day: &str, order: &str, time: &str, accident: Value| {
        json!({"raceDate": day, "placeCode": key.place, "raceNo": 3, "order": order, "raceTime": time,
            "raceClassCode": 3, "accidentName": accident, "situationCode": 1, "trialTime": "3.42", "stTime": "0.25"})
    };
    let mut recent = Map::new();
    let mut wet = Map::new();
    let (mut days90, mut days180, mut career) = (Map::new(), Map::new(), Map::new());
    for car in 1..=8 {
        let run = past("2026-12-25", "4", "3.755", Value::Null);
        recent.insert(code(car), json!([run, past("2026-10-01", "9", "0.000", json!("他落"))]));
        wet.insert(code(car), json!({"aveOrder": 6.4, "raceList": [run]}));
        days90.insert(code(car), json!({
            "stAve": "0.12", "goodTrackTraialAve": "3.32", "goodTrackRaceAve": "3.418", "goodTrackRaceBest": "3.389",
            "goodTrackRaceBestPlace": "山　陽", "runCount": 40, "winCount": 0, "advanceFinalCount": 1,
            "latest10OrderCount": {"1": car, "2": 1, "3": 0, "ohter": 9 - car}
        }));
        days180.insert(
            code(car),
            json!({
                "goodTrackOdds": {"rate2": "31.8", "ratio": "14/44", "runCount": 44},
                "wetTrackOdds": {"rate2": "0.0", "ratio": "0/3", "runCount": 3}
            }),
        );
        career.insert(
            code(car),
            json!({
                "totalWinCount": 27, "thisYearWinCount": 1, "thisYearAdvanceFinalCount": 4, "countOf1th": 685,
                "countOf2th": 632, "countOf3th": 618, "rate1": "17.8", "rate2": "34.3", "rate3": "50.4"
            }),
        );
    }
    let players: Vec<Value> = (1..=8)
        .map(|car| {
            extend(player(car), json!({
                "age": 20 + car, "bikeClass": 2, "bikeName": "カクウ", "rank": format!("B-{car}"), "handicap": 10 * (car / 3),
                "trialRunTime": format!("3.4{car}"), "trialRetryCode": null, "absent": null, "sunnyExpectCode": "◎",
                "raceDev": "098", "rate2": "30.0", "rate3": "33.3", "anotherRaceNo": 8, "anotherRaceNo2": null
            }))
        })
        .collect();
    json!({
        "playerList": players, "latest3List": recent, "latest5WetTrackList": wet, "latest90List": days90,
        "latest180List": days180, "winList": career
    })
}

pub fn result(_key: &RaceKey) -> Value {
    let rows: Vec<Value> = (1..=8)
        .map(|order| {
            extend(
                player(FINISH[order - 1]),
                json!({
                    "order": order, "accidentCode": null, "accidentName": null, "foulCode": null,
                    "raceTime": format!("3.4{order}2"), "st": format!("0.1{order}")
                }),
            )
        })
        .collect();
    let laps: Vec<Value> = (1..=7)
        .rev()
        .map(|lap| {
            let ranks: Vec<Value> = (1..=8)
                .map(|rank| json!({"rank": rank, "carNo": if lap == 7 { FINISH[rank - 1] } else { rank }.to_string()}))
                .collect();
            json!({"lapNo": lap, "rankList": ranks})
        })
        .collect();
    let pay = |list: Value| json!({"typeCode": 0, "typeName": "通常", "list": list});
    json!({"raceResult": rows, "grandNoteList": laps, "refundInfo": {
        "tns": pay(json!([{"carNo": 4, "refund": 400, "pop": 3, "refundVotes": "134"}])),
        "fns": pay(json!([{"carNo": 4, "order": 1, "refund": 240, "pop": 5, "refundVotes": "3"},
            {"carNo": 5, "order": 2, "refund": 110, "pop": 3, "refundVotes": "11"},
            {"carNo": 7, "order": 3, "refund": 100, "pop": 1, "refundVotes": "21"}])),
        "rtw": pay(json!([{"1thCarNo": 4, "2thCarNo": 5, "refund": 780, "pop": 4, "refundVotes": "444"}])),
        "rfw": pay(json!([{"1thCarNo": 4, "2thCarNo": 5, "refund": 390, "pop": 2, "refundVotes": "493"}])),
        "rt3": pay(json!([{"1thCarNo": 4, "2thCarNo": 5, "3thCarNo": 7, "refund": 1590, "pop": 6, "refundVotes": "3639"}])),
        "rf3": pay(json!([{"1thCarNo": 4, "2thCarNo": 5, "3thCarNo": 7, "refund": 260, "pop": 1, "refundVotes": "2903"}])),
        "wid": pay(json!([{"1thCarNo": 4, "2thCarNo": 5, "refund": 140, "pop": 2, "refundVotes": "296"},
            {"1thCarNo": 4, "2thCarNo": 7, "refund": 210, "pop": 4, "refundVotes": "154"},
            {"1thCarNo": 5, "2thCarNo": 7, "refund": 110, "pop": 1, "refundVotes": "532"}])),
        "absent": []
    }})
}

/// `index` 番目(0 始まり)の選手を事故扱いにする。実際の応答と同じく着順は 9
pub fn add_accident(result: &mut Value, index: usize) {
    let row = &mut result["raceResult"][index];
    row["order"] = json!(9);
    row["accidentCode"] = json!(110);
    row["accidentName"] = json!("落車");
    row["raceTime"] = Value::Null;
}

/// `car` 号車が競走戒告を受けたことにする。受けた選手がいなければ、`warningPlayerList` は空
pub fn add_warning(result: &mut Value, car: usize) {
    result["warningPlayerList"] = json!([{"carNo": car, "playerName": NAMES[car - 1]}]);
}

/// 1周だけ走って、不成立になったことにする。2026-12-25 の実際の応答で見た形。
/// 中止のレースも同じ形で、走っていないので、周回の順位もない
pub fn make_void(result: &mut Value) {
    for row in result["raceResult"].as_array_mut().expect("結果の一覧") {
        // 事故の付いた車は 9 のまま
        if row["accidentName"].is_null() {
            row["order"] = json!(0);
        }
        row["raceTime"] = Value::Null;
    }
    for lap in result["grandNoteList"].as_array_mut().expect("周回の一覧") {
        if lap["lapNo"] != 1 {
            lap["rankList"] = json!([{"carNo": "", "rank": 1}]);
        }
    }
    let refund = result["refundInfo"].as_object_mut().expect("払戻");
    for (bet, group) in refund.iter_mut().filter(|(bet, _)| *bet != "absent") {
        let mut row = json!({"pop": 0, "refund": null, "refundVotes": "0"});
        match bet.as_str() {
            "tns" | "fns" => row["carNo"] = Value::Null,
            "rt3" | "rf3" => row = extend(row, json!({"1thCarNo": 0, "2thCarNo": 0, "3thCarNo": 0})),
            _ => row = extend(row, json!({"1thCarNo": 0, "2thCarNo": 0})),
        }
        *group = json!({"typeCode": 3, "typeName": "不成立", "list": [row]});
    }
    refund["absent"] = json!([1, 2, 3, 4, 5, 6, 7, 8]);
}

/// 不成立のレースでは、走った選手も含めて、全員に欠車と同じ印が付く
pub fn mark_all_absent(program: &mut Value) {
    for player in program["playerList"].as_array_mut().expect("選手の一覧") {
        player["absent"] = json!("K");
    }
}

/// 上位3台だけの、タイムのない途中の結果にする。2026-12-31 の実際の応答で見た形
pub fn make_partial(result: &mut Value) {
    let rows = result["raceResult"].as_array_mut().expect("結果の一覧");
    rows.truncate(3);
    for row in rows {
        for key in ["raceTime", "st", "retireFlag", "playerNameEn"] {
            row[key] = Value::Null;
        }
    }
}

pub fn odds() -> Value {
    let price = |cars: &[usize]| format!("{}.5", cars.iter().sum::<usize>());
    let nest = |depth: usize, ordered: bool, range: bool| {
        fn walk(
            path: &mut Vec<usize>,
            depth: usize,
            ordered: bool,
            leaf: &dyn Fn(&[usize]) -> Value,
        ) -> Value {
            if path.len() == depth {
                return leaf(path);
            }
            let mut map = Map::new();
            for car in 1..=8 {
                let usable =
                    if ordered { !path.contains(&car) } else { path.last().is_none_or(|l| car > *l) };
                // 無順の賭式では、残りの車が足りない枝を作らない
                if usable && (ordered || 8 - car >= depth - path.len() - 1) {
                    path.push(car);
                    map.insert(car.to_string(), walk(path, depth, ordered, leaf));
                    path.pop();
                }
            }
            Value::Object(map)
        }
        let leaf = move |cars: &[usize]| {
            if range {
                json!({"min": price(cars), "max": format!("{}.9", cars.iter().sum::<usize>())})
            } else {
                json!(price(cars))
            }
        };
        walk(&mut Vec::new(), depth, ordered, &leaf)
    };
    json!({
        "tnsOddsList": nest(1, true, false), "fnsOddsList": nest(1, true, true),
        "rtwOddsList": nest(2, true, false), "rfwOddsList": nest(2, false, false),
        "rt3OddsList": nest(3, true, false), "rf3OddsList": nest(3, false, false),
        "widOddsList": nest(2, false, true),
        "salesInfo": {"updateDate": "2026-12-29 19:26:34", "oldFlg": 1},
        "expectInfo": {"ai": ["7=5-8"]}, "comment": "架空の講評"
    })
}
