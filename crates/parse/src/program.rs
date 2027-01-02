use crate::scalar::{
    date, finish_order, flag, int, lap_millis, millis, need_array, need_int, need_text, text,
};
use crate::{ParseError, Player, RaceKey};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub car_no: i64,
    pub player: Player,
    pub age: Option<i64>,
    pub rank: Option<String>,
    pub handicap_m: Option<i64>,
    pub bike_class: Option<i64>,
    pub bike_name: Option<String>,
    pub trial_ms: Option<i64>,
    pub trial_retry_code: Option<i64>,
    pub absent: bool,
}

/// 出走表に付いてくる、選手の過去の1走
#[derive(Debug, Clone, PartialEq)]
pub struct PastRun {
    pub player_code: String,
    pub race: RaceKey,
    pub finish_order: Option<i64>,
    pub accident_name: Option<String>,
    pub class_code: Option<i64>,
    pub situation: Option<i64>,
    pub race_ms: Option<i64>,
    pub trial_ms: Option<i64>,
    pub st_ms: Option<i64>,
    /// レースが不成立か。中止を含む
    pub voided: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub entries: Vec<Entry>,
    pub past_runs: Vec<PastRun>,
}

/// 過去の成績が入る項目。同じ走が複数の項目に出てくる
const PAST_LISTS: [&str; 5] =
    ["latest3List", "latest10List", "latest5GoodTrackList", "latest5WetTrackList", "latest5SpotsTrackList"];

pub(crate) fn parse(body: &Value) -> Result<Program, ParseError> {
    let entries = need_array(body, "playerList")?
        .iter()
        .map(|p| {
            Ok(Entry {
                car_no: need_int(p, "carNo")?,
                player: Player::from_value(p)?,
                age: int(p, "age"),
                rank: text(p, "rank"),
                handicap_m: int(p, "handicap"),
                bike_class: int(p, "bikeClass"),
                bike_name: text(p, "bikeName"),
                trial_ms: lap_millis(p, "trialRunTime"),
                trial_retry_code: int(p, "trialRetryCode"),
                absent: flag(p, "absent"),
            })
        })
        .collect::<Result<_, ParseError>>()?;

    // 過去の成績はおまけなので、読めない行があっても出走表は捨てない
    let mut past = BTreeMap::new();
    for list in PAST_LISTS {
        let Some(by_player) = body.get(list).and_then(Value::as_object) else { continue };
        for (code, value) in by_player {
            let runs = value.as_array().or_else(|| value.get("raceList")?.as_array());
            for run in runs.into_iter().flatten().filter_map(|r| past_run(code, r).ok()) {
                past.insert((run.player_code.clone(), run.race), run);
            }
        }
    }
    Ok(Program { entries, past_runs: past.into_values().collect() })
}

fn past_run(player_code: &str, v: &Value) -> Result<PastRun, ParseError> {
    need_text(v, "order")?;
    Ok(PastRun {
        player_code: player_code.to_owned(),
        race: RaceKey::new(need_int(v, "placeCode")?, date(v, "raceDate")?, need_int(v, "raceNo")?)?,
        finish_order: finish_order(int(v, "order")),
        accident_name: text(v, "accidentName"),
        class_code: int(v, "raceClassCode"),
        situation: int(v, "situationCode"),
        race_ms: lap_millis(v, "raceTime"),
        trial_ms: lap_millis(v, "trialTime"),
        st_ms: millis(v, "stTime"),
        voided: matches!(text(v, "materializedName").as_deref(), Some("不成立" | "中止")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;
    use serde_json::json;

    #[test]
    fn reads_entries_and_absence() {
        let mut body = fixtures::program(&fixtures::key(1));
        body["playerList"][2]["absent"] = json!(1);
        body["playerList"][2]["trialRunTime"] = json!("");
        let p = parse(&body).unwrap();
        assert_eq!(p.entries.len(), 8);
        assert_eq!(p.entries[0].trial_ms, Some(3410));
        assert!(!p.entries[0].absent);
        assert!(p.entries[2].absent && p.entries[2].trial_ms.is_none());
    }

    #[test]
    fn the_same_past_run_is_kept_once() {
        let p = parse(&fixtures::program(&fixtures::key(1))).unwrap();
        // 1人につき、近3走と湿走路の両方に出る1走と、事故の1走
        assert_eq!(p.past_runs.len(), 16);
        let accident = p.past_runs.iter().find(|r| r.accident_name.is_some()).unwrap();
        assert_eq!((accident.finish_order, accident.race_ms, accident.st_ms), (None, None, Some(250)));
    }

    #[test]
    fn past_runs_in_a_race_that_did_not_stand_are_marked() {
        let mut body = fixtures::program(&fixtures::key(1));
        body["latest5WetTrackList"] = json!({});
        let voided = |body: &Value| -> Vec<bool> {
            let p = parse(body).unwrap();
            p.past_runs.iter().filter(|r| r.player_code == "0001").map(|r| r.voided).collect()
        };
        assert_eq!(voided(&body), [false, false]);
        // 事故の付いた走でも、レースが不成立なら印が付く
        body["latest3List"]["0001"][0]["materializedName"] = json!("中止");
        body["latest3List"]["0001"][1]["materializedName"] = json!("不成立");
        assert_eq!(voided(&body), [true, true]);
    }

    #[test]
    fn a_broken_past_run_does_not_lose_the_program() {
        let mut body = fixtures::program(&fixtures::key(1));
        body["latest3List"]["0001"][0]["raceDate"] = json!("不明");
        assert_eq!(parse(&body).unwrap().entries.len(), 8);
    }
}
