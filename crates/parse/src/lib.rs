//! autorace.jp の応答を型に変える。通信も DB も使わない。

mod form;
mod info;
mod odds;
mod players;
mod predictions;
mod program;
mod race_result;
mod resource;
mod scalar;
mod schedule;

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;

pub use form::{Form, Share, recent_form};
pub use info::{Conditions, RaceInfo};
pub use odds::{BetType, ComboOdds, Odds, WinOdds};
pub use players::Player;
pub use predictions::strip_predictions;
pub use program::{Entry, PastRun, Program};
pub use race_result::{LapPosition, Payout, RaceResult, ResultRow};
pub use resource::{RaceKey, Resource};
pub use schedule::{ComingMeeting, LiveInfo, Meeting, MeetingDays, RaceDay, coming_meetings, live_info};

use serde_json::Value;

/// 解析の仕方を変えたら上げる。上がると、保存済みの原本から表を作り直す。
pub const PARSER_VERSION: i64 = 4;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("応答に {0} がありません")]
    Missing(&'static str),
    #[error("{0} の値を読めません: {1}")]
    Invalid(&'static str, String),
    /// 項目は読めても、表に入れられない(知らない場や、同じ車番の2行)。保存するときに分かる
    #[error("応答の内容が表に合いません: {0}")]
    Unfit(String),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Parsed {
    Info(Box<RaceInfo>),
    Program(Program),
    Result(RaceResult),
    Odds(Odds),
    Schedule(Vec<MeetingDays>),
    Players(Vec<Player>),
    /// 原本だけ残し、表にはしないもの
    Opaque,
}

impl Parsed {
    /// 応答はあるが中身がまだない(結果の出ていないレースなど)
    pub fn is_blank(&self) -> bool {
        match self {
            Parsed::Program(p) => p.entries.is_empty(),
            Parsed::Result(r) => r.rows.is_empty(),
            Parsed::Odds(o) => o.win.is_empty() && o.combos.is_empty(),
            Parsed::Info(_) | Parsed::Schedule(_) | Parsed::Players(_) | Parsed::Opaque => false,
        }
    }
}

pub fn parse(resource: &Resource, body: &Value) -> Result<Parsed, ParseError> {
    Ok(match resource {
        Resource::Info(_) => Parsed::Info(Box::new(info::parse(body)?)),
        Resource::Program(_) => Parsed::Program(program::parse(body)?),
        Resource::Result(_) => Parsed::Result(race_result::parse(body)?),
        Resource::Odds(_) => Parsed::Odds(odds::parse(body)?),
        Resource::HoldToday => Parsed::Schedule(schedule::parse_today(body)?),
        Resource::HoldRecent(_) => Parsed::Schedule(schedule::parse_recent(body)?),
        Resource::Players => Parsed::Players(players::parse(body)?),
        Resource::Profile(_) => Parsed::Opaque,
    })
}
