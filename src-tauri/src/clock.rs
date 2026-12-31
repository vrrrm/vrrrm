use jiff::{SignedDuration, civil::DateTime};
use std::sync::LazyLock;

/// 今の日本時間。開発版だけは、環境変数 `AUTORACE_NOW`(例 `2026-12-31T16:30:00`)で、開いたときの時刻を変えられる。
/// 締切の前後の画面を、いつでも試すため。収集に使う時計は変えない
pub fn now() -> DateTime {
    static SHIFT: LazyLock<SignedDuration> = LazyLock::new(|| {
        let wanted = std::env::var("AUTORACE_NOW").ok().filter(|_| cfg!(debug_assertions));
        let wanted = wanted.and_then(|t| t.parse::<DateTime>().ok());
        wanted.map_or(SignedDuration::ZERO, |t| t.duration_since(store::jst_now()))
    });
    let shift = *SHIFT;
    store::jst_now().saturating_add(shift)
}
