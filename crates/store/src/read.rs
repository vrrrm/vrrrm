//! 画面に出す内容を読む。ここの型から TypeScript の型も作る(`cargo test` が `src/generated` に書き出す)。

mod days;
mod player;
mod race;
mod search;

pub use days::{DayDetail, DayKey, DayPage, DayRow, LiveMeeting, RaceTab, TodayView};
pub use player::{
    History, HistoryRow, PlayerDetail, PlayerPage, PlayerRow, PlayerStats, Profile, StatGroup, TrackStats,
};
pub use race::{
    EntryRow, LapLine, OddsHistory, OddsLine, OddsPoint, OddsRow, OddsView, PayoutRow, RaceDetail,
    ResultView, Sales, Weather,
};
pub use search::{SearchPage, SearchQuery, SearchRow};

/// 名前は「姓　名」のように空白の数がまちまちなので、空白を除いて比べる
const PLAYER_MATCH: &str = "(player_code LIKE :like ESCAPE '\\'
    OR REPLACE(REPLACE(name, '　', ''), ' ', '') LIKE :like ESCAPE '\\'
    OR REPLACE(REPLACE(kana, '　', ''), ' ', '') LIKE :kana ESCAPE '\\')";

/// 入力された文字を、部分一致の形にする。カナの欄には、ひらがなでも当たるようにする
fn like_patterns(query: &str) -> (String, String) {
    let mut like = String::from("%");
    for c in query.chars().filter(|c| !c.is_whitespace()) {
        if matches!(c, '%' | '_' | '\\') {
            like.push('\\');
        }
        like.push(c);
    }
    like.push('%');
    let to_katakana = |c| match c {
        'ぁ'..='ゖ' => char::from_u32(u32::from(c) + 0x60).unwrap_or(c),
        _ => c,
    };
    let kana = like.chars().map(to_katakana).collect();
    (like, kana)
}

/// `limit` 件より1件多く読んでおき、続きがあるかを見分ける
fn cut<T>(mut rows: Vec<T>, limit: usize) -> (Vec<T>, bool) {
    let more = rows.len() > limit;
    rows.truncate(limit);
    (rows, more)
}
