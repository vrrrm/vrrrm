use serde_json::Value;

/// 公式の予想とコメントを取り除く。人が書いた内容なので、初期値では保存しない
pub fn strip_predictions(body: &mut Value) {
    match body {
        Value::Object(map) => {
            map.retain(|k, _| k != "comment" && k != "expectInfo" && !k.ends_with("ExpectCode"));
            map.values_mut().for_each(strip_predictions);
        }
        Value::Array(list) => list.iter_mut().for_each(strip_predictions),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_predictions_are_removed() {
        let mut body = json!({
            "comment": "講評", "expectInfo": {"ai": ["1=2-3"]}, "tnsOddsList": {"1": "2.0"},
            "playerList": [{"carNo": 1, "aiExpectCode": "◎", "sunnyExpectCode": "", "raceDev": "50"}]
        });
        strip_predictions(&mut body);
        assert_eq!(body, json!({"tnsOddsList": {"1": "2.0"}, "playerList": [{"carNo": 1, "raceDev": "50"}]}));
    }
}
