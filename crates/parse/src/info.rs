use crate::resource::race_no;
use crate::scalar::{int, real, text};
use crate::{Meeting, ParseError};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conditions {
    pub weather: Option<String>,
    pub temp: Option<f64>,
    pub humid: Option<f64>,
    pub road_temp: Option<f64>,
    pub situation: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RaceInfo {
    pub meeting: Meeting,
    pub day_no: Option<i64>,
    pub final_race_no: Option<i64>,
    pub race_name: Option<String>,
    pub class_code: Option<i64>,
    pub distance_m: Option<i64>,
    pub start_time: Option<String>,
    pub vote_close_time: Option<String>,
    /// 応答を受けたときの、場の最新の値。どのレースの応答にも同じ値が入り、走り終えた後も変わる
    pub before: Conditions,
    /// 発走時点
    pub at_start: Conditions,
}

pub(crate) fn parse(body: &Value) -> Result<RaceInfo, ParseError> {
    Ok(RaceInfo {
        meeting: Meeting::from_value(body)?,
        day_no: int(body, "paragraphday"),
        final_race_no: race_no(int(body, "finalRaceNo")),
        race_name: text(body, "raceName"),
        class_code: int(body, "classCode"),
        distance_m: int(body, "distance"),
        start_time: text(body, "raceStartTime"),
        vote_close_time: text(body, "telvoteTime"),
        before: Conditions {
            weather: text(body, "weather"),
            temp: real(body, "temp"),
            humid: real(body, "humid"),
            road_temp: real(body, "roadtemp"),
            situation: int(body, "situationCode"),
        },
        at_start: Conditions {
            weather: text(body, "raceWeather"),
            temp: real(body, "raceTemp"),
            humid: real(body, "raceHumid"),
            road_temp: real(body, "raceRoadtemp"),
            situation: int(body, "raceSituationCode"),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn keeps_both_sets_of_conditions() {
        let info = parse(&fixtures::info(&fixtures::key(1))).unwrap();
        assert_eq!(info.before.weather.as_deref(), Some("晴"));
        assert_eq!(info.at_start.weather.as_deref(), Some("曇"));
        assert_eq!((info.before.road_temp, info.at_start.road_temp), (Some(3.0), Some(9.0)));
        assert_eq!((info.day_no, info.final_race_no), (Some(3), Some(12)));
        assert_eq!(info.meeting.grade_name.as_deref(), Some("普通開催"));
    }

    #[test]
    fn changed_shape_is_an_error() {
        assert_eq!(parse(&serde_json::json!({})), Err(ParseError::Missing("placeCode")));
    }
}
