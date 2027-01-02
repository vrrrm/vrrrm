use crate::ParseError;
use jiff::civil::Date;
use std::{fmt, str::FromStr};

/// 1レースを指す。場は1桁の公式コード
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RaceKey {
    pub date: Date,
    pub place: u8,
    pub race_no: u8,
}

/// 番号は2桁まで
const MAX_RACE_NO: u8 = 99;

/// レース番号としてありえる数だけを残す
pub(crate) fn race_no(n: Option<i64>) -> Option<i64> {
    n.filter(|n| (1..=MAX_RACE_NO.into()).contains(n))
}

impl RaceKey {
    pub fn new(place: i64, date: Date, race_no: i64) -> Result<Self, ParseError> {
        let digit = |name, v: i64, max| {
            u8::try_from(v)
                .ok()
                .filter(|n| (1..=max).contains(n))
                .ok_or_else(|| ParseError::Invalid(name, v.to_string()))
        };
        Ok(Self {
            date,
            place: digit("placeCode", place, 9)?,
            race_no: digit("raceNo", race_no, MAX_RACE_NO)?,
        })
    }

    /// `YYYYMMDD * 1000 + 場 * 100 + レース番号`
    pub fn id(&self) -> i64 {
        let ymd = i64::from(self.date.year()) * 10_000
            + i64::from(self.date.month()) * 100
            + i64::from(self.date.day());
        ymd * 1000 + i64::from(self.place) * 100 + i64::from(self.race_no)
    }

    /// `id` の逆
    pub fn from_id(id: i64) -> Result<Self, ParseError> {
        let bad = || ParseError::Invalid("race_id", id.to_string());
        let ymd = id / 1000;
        let part = |n: i64| i8::try_from(n % 100).map_err(|_| bad());
        let year = i16::try_from(ymd / 10_000).map_err(|_| bad())?;
        let date = Date::new(year, part(ymd / 100)?, part(ymd)?).map_err(|_| bad())?;
        Self::new(id / 100 % 10, date, id % 100)
    }
}

impl fmt::Display for RaceKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{}", self.place, self.date, self.race_no)
    }
}

/// サイトから取る1単位。文字列の形は DB のキーになるので変えない
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Resource {
    Info(RaceKey),
    Program(RaceKey),
    Result(RaceKey),
    Odds(RaceKey),
    HoldToday,
    HoldRecent(u8),
    Players,
    Profile(String),
}

impl Resource {
    pub fn race(&self) -> Option<&RaceKey> {
        match self {
            Resource::Info(k) | Resource::Program(k) | Resource::Result(k) | Resource::Odds(k) => Some(k),
            _ => None,
        }
    }
}

impl fmt::Display for Resource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Resource::Info(k) => write!(f, "info/{k}"),
            Resource::Program(k) => write!(f, "program/{k}"),
            Resource::Result(k) => write!(f, "result/{k}"),
            Resource::Odds(k) => write!(f, "odds/{k}"),
            Resource::HoldToday => f.write_str("hold/today"),
            Resource::HoldRecent(place) => write!(f, "hold/recent/{place}"),
            Resource::Players => f.write_str("players"),
            Resource::Profile(code) => write!(f, "profile/{code}"),
        }
    }
}

impl FromStr for Resource {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || ParseError::Invalid("resource", s.to_owned());
        let parts: Vec<&str> = s.split('/').collect();
        Ok(match parts.as_slice() {
            ["hold", "today"] => Resource::HoldToday,
            ["hold", "recent", place] => Resource::HoldRecent(place.parse().map_err(|_| bad())?),
            ["players"] => Resource::Players,
            ["profile", code] if !code.is_empty() => Resource::Profile((*code).to_owned()),
            [kind, place, date, no] => {
                let key = RaceKey::new(
                    place.parse().map_err(|_| bad())?,
                    date.parse().map_err(|_| bad())?,
                    no.parse().map_err(|_| bad())?,
                )?;
                match *kind {
                    "info" => Resource::Info(key),
                    "program" => Resource::Program(key),
                    "result" => Resource::Result(key),
                    "odds" => Resource::Odds(key),
                    _ => return Err(bad()),
                }
            }
            _ => return Err(bad()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn race_id_is_readable() {
        assert_eq!(RaceKey::new(3, date(2026, 12, 26), 1).unwrap().id(), 20261226301);
        assert_eq!(RaceKey::new(6, date(2026, 1, 2), 12).unwrap().id(), 20260102612);
    }

    #[test]
    fn race_id_can_be_read_back() {
        for key in [RaceKey::new(3, date(2026, 12, 26), 1), RaceKey::new(6, date(2026, 1, 2), 12)] {
            let key = key.unwrap();
            assert_eq!(RaceKey::from_id(key.id()), Ok(key));
        }
        for id in [0, -1, 20261301301, 20261226001, 20261226300, i64::MAX] {
            assert!(RaceKey::from_id(id).is_err(), "{id}");
        }
    }

    #[test]
    fn resource_text_round_trips() {
        for s in [
            "info/3/2026-12-26/1",
            "program/3/2026-12-26/12",
            "result/6/2026-01-02/7",
            "odds/2/2026-12-26/3",
            "hold/today",
            "hold/recent/5",
            "players",
            "profile/0001",
        ] {
            assert_eq!(s.parse::<Resource>().unwrap().to_string(), s);
        }
    }

    #[test]
    fn broken_resource_is_rejected() {
        for s in
            ["", "info", "info/3/2026-13-01/1", "info/0/2026-12-26/1", "other/3/2026-12-26/1", "profile/"]
        {
            assert!(s.parse::<Resource>().is_err(), "{s}");
        }
    }
}
