//! API は同じ項目を数値でも文字列でも返すので、ここで吸収する。

use crate::ParseError;
use serde_json::Value;

pub(crate) fn to_int(v: &Value) -> Option<i64> {
    match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

pub(crate) fn int(v: &Value, key: &str) -> Option<i64> {
    v.get(key).and_then(to_int)
}

/// 前後の空白(全角を含む)を除く。空なら `None`
pub(crate) fn text(v: &Value, key: &str) -> Option<String> {
    let s = match v.get(key)? {
        Value::String(s) => s.trim().to_owned(),
        Value::Number(n) => n.to_string(),
        _ => return None,
    };
    (!s.is_empty()).then_some(s)
}

pub(crate) fn real(v: &Value, key: &str) -> Option<f64> {
    to_real(v.get(key)?)
}

pub(crate) fn to_real(v: &Value) -> Option<f64> {
    match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok().filter(|f: &f64| f.is_finite()),
        _ => None,
    }
}

/// `null`・`false`・0・空文字のほかは真
pub(crate) fn flag(v: &Value, key: &str) -> bool {
    match v.get(key) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !matches!(s.trim(), "" | "0"),
        Some(_) => true,
    }
}

/// 秒の小数を 1/1000 秒の整数にする("3.462" -> 3462)
pub(crate) fn millis(v: &Value, key: &str) -> Option<i64> {
    let s = text(v, key)?;
    let (sign, digits) = match s.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, s.as_str()),
    };
    let (whole, frac) = digits.split_once('.').unwrap_or((digits, ""));
    let numeric = |p: &str| p.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || whole.len() > 6 || frac.len() > 3 || !numeric(whole) || !numeric(frac) {
        return None;
    }
    let frac: i64 = format!("{frac:0<3}").parse().ok()?;
    Some(sign * (whole.parse::<i64>().ok()? * 1000 + frac))
}

/// 走破タイムと試走。計測できなかったときの "0.000" は `None`
pub(crate) fn lap_millis(v: &Value, key: &str) -> Option<i64> {
    millis(v, key).filter(|ms| *ms > 0)
}

/// 完走したときの着順。事故は 9 で返るので `None`
pub(crate) fn finish_order(api_order: Option<i64>) -> Option<i64> {
    api_order.filter(|o| (1..=8).contains(o))
}

pub(crate) fn need_int(v: &Value, key: &'static str) -> Result<i64, ParseError> {
    let raw = v.get(key).ok_or(ParseError::Missing(key))?;
    to_int(raw).ok_or_else(|| ParseError::Invalid(key, raw.to_string()))
}

pub(crate) fn need_text(v: &Value, key: &'static str) -> Result<String, ParseError> {
    text(v, key).ok_or(ParseError::Missing(key))
}

pub(crate) fn need_array<'a>(v: &'a Value, key: &'static str) -> Result<&'a Vec<Value>, ParseError> {
    match v.get(key) {
        Some(Value::Array(a)) => Ok(a),
        Some(other) => Err(ParseError::Invalid(key, kind(other).to_owned())),
        None => Err(ParseError::Missing(key)),
    }
}

pub(crate) fn date(v: &Value, key: &'static str) -> Result<jiff::civil::Date, ParseError> {
    let s = need_text(v, key)?;
    s.parse().map_err(|_| ParseError::Invalid(key, s))
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "真偽値",
        Value::Number(_) => "数値",
        Value::String(_) => "文字列",
        Value::Array(_) => "配列",
        Value::Object(_) => "オブジェクト",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn times_become_exact_thousandths() {
        let v = json!({"a": "3.462", "b": "3.41", "c": "0.09", "d": "-0.02", "e": 3.5, "f": "", "g": null, "h": "F", "i": "1.2345"});
        let got: Vec<_> = "abcdefghi".chars().map(|k| millis(&v, &k.to_string())).collect();
        let want = [Some(3462), Some(3410), Some(90), Some(-20), Some(3500), None, None, None, None];
        assert_eq!(got, want);
    }

    #[test]
    fn unmeasured_time_is_none_but_zero_start_is_kept() {
        let v = json!({"race": "0.000", "st": "0.00"});
        assert_eq!(lap_millis(&v, "race"), None);
        assert_eq!(millis(&v, "st"), Some(0));
    }

    #[test]
    fn numbers_and_strings_are_read_alike() {
        let v = json!({"n": 4, "s": "4", "x": "４", "z": "0"});
        assert_eq!((int(&v, "n"), int(&v, "s"), int(&v, "x")), (Some(4), Some(4), None));
        assert!(!flag(&v, "z") && flag(&v, "n") && !flag(&v, "none"));
    }

    #[test]
    fn full_width_blank_is_empty() {
        assert_eq!(text(&json!({"a": "　"}), "a"), None);
    }
}
