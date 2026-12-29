use jiff::{Timestamp, civil::DateTime, tz};

/// 日本時間の現在時刻。PC の時刻帯の設定に左右されない
pub fn jst_now() -> DateTime {
    Timestamp::now().to_zoned_datetime(tz::TimeZone::fixed(tz::offset(9))).datetime()
}

pub(crate) fn stamp(t: DateTime) -> String {
    t.strftime("%Y-%m-%dT%H:%M:%S").to_string()
}
