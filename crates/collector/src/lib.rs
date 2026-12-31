//! autorace.jp からの収集。送信はすべてここの1本の列を通る。
//!
//! 守ること: 送信の間隔を空ける、1日の上限を超えない、断られたら止まる、勝手に巡回しない。

mod endpoint;
mod engine;
mod transport;
mod worker;

pub use endpoint::{Request, result_page};
pub use engine::{Clock, Engine, Limits, Step, SystemClock};
pub use transport::{Http, Response, Session, Transport};
pub use worker::{Collector, RunState, StartError};

pub const SITE: &str = "https://autorace.jp";
