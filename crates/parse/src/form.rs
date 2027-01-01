//! 出走表に付いてくる近況。表には残さず、画面に出すときに原本から読む。

use crate::scalar::{int, lap_millis, real, text};
use serde_json::Value;

/// 2連対率と、その元になった数
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    pub rate2: f64,
    pub hits: i64,
    pub runs: i64,
}

/// 1人分の近況。どれも、出走表を取った日ではなくレース当日の値。
/// 率は着順のない走の数え方が分からず、数え直しても合わないので、公式の値をそのまま持つ
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Form {
    pub car_no: i64,
    /// 同じ日に乗る、ほかのレース
    pub other_races: Vec<i64>,
    /// 近10走の1着、2着、3着、着外の数
    pub last10: Option<[i64; 4]>,
    pub last10_rate2: Option<f64>,
    pub last10_rate3: Option<f64>,
    /// ここから5つは近90日。ST のほかは良走路だけ
    pub st_ms: Option<i64>,
    pub trial_ms: Option<i64>,
    pub race_ms: Option<i64>,
    pub best_ms: Option<i64>,
    pub best_place: Option<String>,
    /// 試走偏差。良走路の平均競走と平均試走の差
    pub gap_ms: Option<i64>,
    /// 近180日の、良走路と湿走路
    pub good: Option<Share>,
    pub wet: Option<Share>,
    pub year_wins: Option<i64>,
    pub year_finals: Option<i64>,
    /// ここからは通算
    pub wins: Option<i64>,
    pub places: Option<[i64; 3]>,
    pub rate1: Option<f64>,
    pub rate2: Option<f64>,
    pub rate3: Option<f64>,
}

/// 出走表の応答から近況を読む。おまけなので、読めない項目は空にする。
/// 元になる走がない値は、応答では 0 で来る。本当に 0 だったように見えるので、これも空にする
pub fn recent_form(body: &Value) -> Vec<Form> {
    let players = body.get("playerList").and_then(Value::as_array);
    players
        .into_iter()
        .flatten()
        .filter_map(|p| {
            let code = text(p, "playerCode")?;
            let of = |list: &str| body.get(list).and_then(|l| l.get(&code)).unwrap_or(&Value::Null);
            let (recent, half, career) = (of("latest90List"), of("latest180List"), of("winList"));
            // "ohter" は公式の綴り
            let last10 = recent.get("latest10OrderCount").and_then(|v| all(v, ["1", "2", "3", "ohter"]));
            let rate10 = |key| real(p, key).filter(|_| last10 != Some([0; 4]));
            let trial_ms = lap_millis(recent, "goodTrackTraialAve");
            let race_ms = lap_millis(recent, "goodTrackRaceAve");
            Some(Form {
                car_no: int(p, "carNo")?,
                other_races: ["anotherRaceNo", "anotherRaceNo2"]
                    .iter()
                    .filter_map(|key| int(p, key).filter(|n| *n > 0))
                    .collect(),
                last10,
                last10_rate2: rate10("rate2"),
                last10_rate3: rate10("rate3"),
                st_ms: lap_millis(recent, "stAve"),
                trial_ms,
                race_ms,
                best_ms: lap_millis(recent, "goodTrackRaceBest"),
                best_place: text(recent, "goodTrackRaceBestPlace"),
                gap_ms: trial_ms.and(race_ms).and_then(|_| int(p, "raceDev")),
                good: share(half.get("goodTrackOdds")),
                wet: share(half.get("wetTrackOdds")),
                year_wins: int(career, "thisYearWinCount"),
                year_finals: int(career, "thisYearAdvanceFinalCount"),
                wins: int(career, "totalWinCount"),
                places: all(career, ["countOf1th", "countOf2th", "countOf3th"]),
                rate1: real(career, "rate1"),
                rate2: real(career, "rate2"),
                rate3: real(career, "rate3"),
            })
        })
        .collect()
}

/// 1つでも読めなければ、組ごと空にする
fn all<const N: usize>(v: &Value, keys: [&str; N]) -> Option<[i64; N]> {
    let mut out = [0; N];
    for (out, key) in out.iter_mut().zip(keys) {
        *out = int(v, key)?;
    }
    Some(out)
}

/// `{"rate2": "31.8", "ratio": "14/44", "runCount": 44}`
fn share(v: Option<&Value>) -> Option<Share> {
    let v = v?;
    let ratio = text(v, "ratio")?;
    let (hits, runs) = ratio.split_once('/')?;
    let (hits, runs) = (hits.trim().parse().ok()?, runs.trim().parse().ok()?);
    (runs > 0).then_some(Share { rate2: real(v, "rate2")?, hits, runs })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use serde_json::json;

    #[test]
    fn reads_the_form_of_each_rider() {
        let forms = recent_form(&fixtures::program(&fixtures::key(1)));
        assert_eq!(forms.len(), 8);
        let form = Form {
            car_no: 2,
            other_races: vec![8],
            last10: Some([2, 1, 0, 7]),
            last10_rate2: Some(30.0),
            last10_rate3: Some(33.3),
            st_ms: Some(120),
            trial_ms: Some(3320),
            race_ms: Some(3418),
            best_ms: Some(3389),
            best_place: Some("山　陽".into()),
            gap_ms: Some(98),
            good: Some(Share { rate2: 31.8, hits: 14, runs: 44 }),
            wet: Some(Share { rate2: 0.0, hits: 0, runs: 3 }),
            year_wins: Some(1),
            year_finals: Some(4),
            wins: Some(27),
            places: Some([685, 632, 618]),
            rate1: Some(17.8),
            rate2: Some(34.3),
            rate3: Some(50.4),
        };
        assert_eq!(forms[1], form);
    }

    /// しばらく走っていない選手。公式は、値がないところに 0 を入れてくる
    #[test]
    fn zeros_without_runs_are_left_empty() {
        let mut body = fixtures::program(&fixtures::key(1));
        body["playerList"][0]["rate2"] = json!("0.0");
        body["playerList"][0]["rate3"] = json!("0.0");
        body["playerList"][0]["raceDev"] = json!("000");
        body["latest90List"]["0001"] = json!({
            "latest10OrderCount": {"1": 0, "2": 0, "3": 0, "ohter": 0}, "runCount": 0, "stAve": "0.00",
            "goodTrackTraialAve": "0.00", "goodTrackRaceAve": "0.000", "goodTrackRaceBest": "0.000",
            "goodTrackRaceBestPlace": null
        });
        let none = json!({"rate2": "0.0", "ratio": "0/0", "runCount": 0});
        body["latest180List"]["0001"] = json!({"goodTrackOdds": none, "wetTrackOdds": none});
        let all = recent_form(&body);
        let form = &all[0];
        let empty = Form {
            car_no: form.car_no,
            other_races: form.other_races.clone(),
            last10: Some([0; 4]),
            year_wins: form.year_wins,
            year_finals: form.year_finals,
            wins: form.wins,
            places: form.places,
            rate1: form.rate1,
            rate2: form.rate2,
            rate3: form.rate3,
            ..Form::default()
        };
        assert_eq!(*form, empty);
        assert!(form.wins.is_some() && form.rate1.is_some(), "通算は残る");
        assert_eq!(all[1].wet, Some(Share { rate2: 0.0, hits: 0, runs: 3 }), "走っての 0% は残す");

        // 着外ばかりの 0% は、本当の 0%
        body["latest90List"]["0001"]["latest10OrderCount"]["ohter"] = json!(10);
        assert_eq!(recent_form(&body)[0].last10_rate2, Some(0.0));
    }

    /// 走ったことのない選手や、形の変わった応答
    #[test]
    fn what_cannot_be_read_is_left_empty() {
        let mut body = fixtures::program(&fixtures::key(1));
        body["latest90List"]["0001"]["latest10OrderCount"]["3"] = json!(null);
        body["latest90List"]["0001"]["goodTrackRaceAve"] = json!("0.000");
        body["latest180List"]["0001"]["wetTrackOdds"] = json!({"rate2": null, "ratio": null, "runCount": 0});
        body["winList"].as_object_mut().unwrap().remove("0001");
        let form = &recent_form(&body)[0];
        assert_eq!((form.last10, form.race_ms, &form.wet, form.places), (None, None, &None, None));
        assert!(form.good.is_some() && form.st_ms.is_some());
        assert_eq!(recent_form(&json!({"playerList": [{"carNo": 1}]})), []);
        assert_eq!(recent_form(&json!({})), []);
    }
}
