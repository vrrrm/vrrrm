//! 資源ごとの呼び方と、応答の包みの外し方。

use parse::{RaceKey, Resource};
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub path: &'static str,
    /// あれば POST、なければ GET
    pub body: Option<Value>,
}

/// セッションの Cookie を受け取るための画面
pub(crate) const SESSION: Request = Request { path: "/race_info/", body: None };

pub(crate) fn request_for(resource: &Resource) -> Request {
    let race = |path, k: &RaceKey| Request {
        path,
        body: Some(json!({"placeCode": k.place, "raceDate": k.date.to_string(), "raceNo": k.race_no})),
    };
    match resource {
        Resource::Info(k) => race("/race_info/OtherRaceInfo", k),
        Resource::Program(k) => race("/race_info/Program", k),
        Resource::Result(k) => race("/race_info/RaceResult", k),
        Resource::Odds(k) => race("/race_info/Odds", k),
        Resource::HoldToday => Request { path: "/race_info/XML/Hold/Today", body: None },
        Resource::HoldRecent(place) => {
            Request { path: "/race_info/XML/Hold/Recent", body: Some(json!({"placeCode": place})) }
        }
        Resource::Players => Request { path: "/race_info/Players", body: None },
        Resource::Profile(code) => {
            Request { path: "/race_info/Profile", body: Some(json!({"playerCode": code})) }
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Answer {
    Body(Value),
    /// 該当なし(コード 4101)
    Empty,
    Refused(String),
    /// JSON ではない。セッション切れやメンテナンスの画面が返ったとき
    Page,
}

pub(crate) fn read_answer(text: &str) -> Answer {
    let Ok(mut envelope) = serde_json::from_str::<Value>(text) else { return Answer::Page };
    if envelope["result"] == "Success" {
        return Answer::Body(envelope["body"].take());
    }
    let error = &envelope["errors"][0];
    let code = match &error["code"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => "不明".to_owned(),
    };
    if code == "4101" {
        return Answer::Empty;
    }
    Answer::Refused(format!("コード {code}: {}", error["message"].as_str().unwrap_or("説明なし")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_requests_carry_the_key() {
        let r = request_for(&"result/3/2026-12-26/7".parse().unwrap());
        assert_eq!(r.path, "/race_info/RaceResult");
        assert_eq!(r.body, Some(json!({"placeCode": 3, "raceDate": "2026-12-26", "raceNo": 7})));
        assert_eq!(request_for(&Resource::HoldToday).body, None);
    }

    #[test]
    fn answers_are_told_apart() {
        assert_eq!(read_answer(r#"{"result":"Success","body":{"a":1}}"#), Answer::Body(json!({"a": 1})));
        assert_eq!(read_answer(r#"{"result":"Error","errors":[{"code":"4101"}]}"#), Answer::Empty);
        assert_eq!(read_answer(r#"{"result":"Error","errors":[{"code":4101}]}"#), Answer::Empty);
        assert_eq!(read_answer("<html>メンテナンス中</html>"), Answer::Page);
        for text in [r#"{"result":"Error","errors":[{"code":"5000","message":"x"}]}"#, "{}", "[]", "null"] {
            assert!(matches!(read_answer(text), Answer::Refused(_)), "{text}");
        }
    }
}
