use crate::ParseError;
use crate::resource::race_no;
use crate::scalar::{date, int, need_array, need_int, text};
use jiff::{Span, civil::Date};
use serde_json::Value;

/// 数日間の開催。空の項目は `None` にし、保存側が既存の値を消さないようにする
#[derive(Debug, Clone, PartialEq)]
pub struct Meeting {
    pub place_code: i64,
    pub period_start: Date,
    pub period_end: Option<Date>,
    pub title: Option<String>,
    pub grade_code: Option<i64>,
    pub grade_name: Option<String>,
    pub nighter_name: Option<String>,
}

impl Meeting {
    pub(crate) fn from_value(v: &Value) -> Result<Self, ParseError> {
        Ok(Self {
            place_code: need_int(v, "placeCode")?,
            period_start: date(v, "periodStartDate")?,
            period_end: date(v, "periodEndDate").ok(),
            title: text(v, "title"),
            grade_code: int(v, "gradeCode"),
            grade_name: text(v, "gradeName"),
            nighter_name: text(v, "nighterName"),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RaceDay {
    pub date: Date,
    pub day_no: Option<i64>,
    pub final_race_no: Option<i64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeetingDays {
    pub meeting: Meeting,
    pub days: Vec<RaceDay>,
}

pub(crate) fn parse_today(body: &Value) -> Result<Vec<MeetingDays>, ParseError> {
    need_array(body, "today")?
        .iter()
        // 日数が 0 の項目は、まだ始まっていない開催
        .filter(|v| int(v, "paragraphday").is_some_and(|d| d > 0))
        .map(|v| {
            let meeting = Meeting::from_value(v)?;
            let day_no = need_int(v, "paragraphday")?;
            let date = Span::new()
                .try_days(day_no - 1)
                .and_then(|days| meeting.period_start.checked_add(days))
                .map_err(|_| ParseError::Invalid("paragraphday", day_no.to_string()))?;
            let day = RaceDay { date, day_no: Some(day_no), final_race_no: None };
            Ok(MeetingDays { meeting, days: vec![day] })
        })
        .collect()
}

/// 「本日の開催」にだけ付いてくる、開催中のレースと中継の時刻
#[derive(Debug, Clone, PartialEq)]
pub struct LiveInfo {
    pub place_code: i64,
    pub race_no: Option<i64>,
    pub race_name: Option<String>,
    pub distance_m: Option<i64>,
    pub race_start_time: Option<String>,
    pub vote_close_time: Option<String>,
    pub live_start_time: Option<String>,
    pub live_end_time: Option<String>,
}

/// 本日の開催の応答から、中継の時刻などを読む。表には残さないので、読めない項目は飛ばす
pub fn live_info(body: &Value) -> Vec<LiveInfo> {
    let list = body.get("today").and_then(Value::as_array);
    list.into_iter()
        .flatten()
        .filter_map(|v| {
            Some(LiveInfo {
                place_code: int(v, "placeCode")?,
                race_no: int(v, "nowRaceNo").filter(|n| *n > 0),
                race_name: text(v, "raceName"),
                distance_m: int(v, "distance"),
                race_start_time: text(v, "raceStartTime"),
                vote_close_time: text(v, "telvoteTime"),
                live_start_time: text(v, "liveStartTime"),
                live_end_time: text(v, "liveEndTime"),
            })
        })
        .collect()
}

/// これから始まる開催。表には残さない
#[derive(Debug, Clone, PartialEq)]
pub struct ComingMeeting {
    pub meeting: Meeting,
    /// 明日が何日目か
    pub day_no: Option<i64>,
    pub live_start_time: Option<String>,
    pub live_end_time: Option<String>,
}

/// 本日の開催の応答から、明日の開催と、各場の次の開催を読む。明日始まるものは、両方に入っているので、明日にだけ残す
pub fn coming_meetings(body: &Value) -> (Vec<ComingMeeting>, Vec<ComingMeeting>) {
    let read = |list: &str| -> Vec<ComingMeeting> {
        let list = body.get(list).and_then(Value::as_array);
        list.into_iter()
            .flatten()
            .filter_map(|v| {
                Some(ComingMeeting {
                    meeting: Meeting::from_value(v).ok()?,
                    day_no: int(v, "paragraphday").filter(|n| *n > 0),
                    live_start_time: text(v, "liveStartTime"),
                    live_end_time: text(v, "liveEndTime"),
                })
            })
            .collect()
    };
    let same = |a: &Meeting, b: &Meeting| (a.place_code, a.period_start) == (b.place_code, b.period_start);
    let (tomorrow, mut next) = (read("tomorrow"), read("next"));
    next.retain(|n| !tomorrow.iter().any(|t| same(&t.meeting, &n.meeting)));
    next.sort_by_key(|n| (n.meeting.period_start, n.meeting.place_code));
    (tomorrow, next)
}

pub(crate) fn parse_recent(body: &Value) -> Result<Vec<MeetingDays>, ParseError> {
    let list = body.as_array().ok_or(ParseError::Missing("開催の一覧"))?;
    list.iter()
        .map(|v| {
            let meeting = Meeting::from_value(v)?;
            let days = need_array(v, "raceList")?
                .iter()
                .filter(|d| text(d, "raceDate").is_some())
                .map(|d| {
                    let date = date(d, "raceDate")?;
                    let nth = meeting.period_start.until(date).map(|s| i64::from(s.get_days()) + 1);
                    Ok(RaceDay {
                        date,
                        day_no: nth.ok().filter(|n| *n > 0),
                        final_race_no: race_no(int(d, "finalRaceNo")),
                    })
                })
                .collect::<Result<_, ParseError>>()?;
            Ok(MeetingDays { meeting, days })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use serde_json::json;

    #[test]
    fn today_uses_the_day_number() {
        let body = json!({"today": [
            {"placeCode": 3, "periodStartDate": "2026-12-30", "periodEndDate": "2027-01-02", "paragraphday": 3, "gradeName": "G1"},
            {"placeCode": 2, "periodStartDate": "2027-01-05", "periodEndDate": "2027-01-07", "paragraphday": 0}
        ]});
        let got = parse_today(&body).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].days[0].date, date(2027, 1, 1));
    }

    #[test]
    fn recent_leaves_unknown_grade_empty() {
        let body = json!([{"placeCode": 3, "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26",
        "title": "架空開催", "raceList": [
            {"raceDate": "2026-12-24", "finalRaceNo": 12}, {"raceDate": "2026-12-26", "finalRaceNo": 0}, {"raceDate": ""}
        ]}]);
        let got = parse_recent(&body).unwrap();
        assert_eq!(got[0].meeting.grade_name, None);
        let days: Vec<_> = got[0].days.iter().map(|d| (d.day_no, d.final_race_no)).collect();
        assert_eq!(days, [(Some(1), Some(12)), (Some(3), None)]);
    }

    #[test]
    fn a_meeting_that_starts_tomorrow_is_listed_once() {
        let listed = |place: i64, start: &str| {
            json!({"placeCode": place, "periodStartDate": start, "periodEndDate": null, "paragraphday": 1,
                "title": "架空開催", "liveStartTime": "10:15", "liveEndTime": "16:40"})
        };
        let body = json!({
            "tomorrow": [listed(4, "2027-01-01"), {"placeCode": 5}],
            "next": [listed(6, "2027-01-03"), listed(4, "2027-01-01"), listed(2, "2027-01-02")]
        });
        let (tomorrow, next) = coming_meetings(&body);
        let keys = |list: &[ComingMeeting]| -> Vec<_> {
            list.iter().map(|c| (c.meeting.place_code, c.meeting.period_start.day())).collect()
        };
        assert_eq!((keys(&tomorrow), keys(&next)), (vec![(4, 1)], vec![(2, 2), (6, 3)]));
        assert_eq!((tomorrow[0].day_no, tomorrow[0].live_end_time.as_deref()), (Some(1), Some("16:40")));
        assert_eq!(coming_meetings(&json!({"today": []})), (vec![], vec![]));
    }
}
