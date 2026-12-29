use crate::ParseError;
use crate::scalar::{flag, int, need_array, need_text, text};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct Player {
    pub code: String,
    pub name: String,
    pub kana: Option<String>,
    pub home_place_code: Option<i64>,
    pub graduation: Option<String>,
    /// 応答に書かれていないときは `None`
    pub retired: Option<bool>,
}

impl Player {
    pub(crate) fn from_value(v: &Value) -> Result<Self, ParseError> {
        Ok(Self {
            code: need_text(v, "playerCode")?,
            name: need_text(v, "playerName")?,
            kana: text(v, "playerNameKana"),
            home_place_code: int(v, "placeCode"),
            graduation: text(v, "graduationCode"),
            retired: v.get("retireFlag").map(|_| flag(v, "retireFlag")),
        })
    }
}

pub(crate) fn parse(body: &Value) -> Result<Vec<Player>, ParseError> {
    let groups = body.as_array().ok_or(ParseError::Missing("選手の一覧"))?;
    let mut players = Vec::new();
    for group in groups {
        for p in need_array(group, "playerList")? {
            players.push(Player::from_value(p)?);
        }
    }
    Ok(players)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn groups_are_flattened() {
        let body = json!([
            {"key": "a", "playerList": [{"playerCode": "0001", "playerName": "架空　一郎", "playerNameKana": "カクウ　イチロウ", "placeCode": 3}]},
            {"key": "b", "playerList": []}
        ]);
        let got = parse(&body).unwrap();
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].kana.as_deref(), got[0].retired), (Some("カクウ　イチロウ"), None));
    }
}
