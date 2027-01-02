//! 画面に出す内容を読む。ここの型から TypeScript の型も作る(`cargo test` が `src/generated` に書き出す)。

mod compare;
mod days;
mod line;
mod meeting;
mod memo;
mod player;
mod race;
mod search;
mod times;

pub use compare::{Compared, Comparison};
pub use days::{
    CollectPlan, ComingRow, DayDetail, DayKey, DayMonth, DayRow, FavoriteRun, LiveMeeting, OddsGaps,
    TodayView,
};
pub use line::{RaceLine, TopRider};
pub use meeting::{MeetingDay, MeetingDetail, MeetingRider};
pub use memo::{MemoPage, PlayerMemoRow, RaceMemoRow};
pub use player::{
    History, HistoryRow, PaceStats, PlayerDetail, PlayerFilter, PlayerPage, PlayerRow, PlayerStats, Profile,
    RunFilter, StatGroup, TrackStats,
};
pub use race::{
    EntryRow, LapLine, MeetingRun, OddsHistory, OddsLine, OddsPoint, OddsRow, OddsView, PayoutRow,
    RaceDetail, ResultView, Sales, Weather,
};
pub use search::{RacePage, SearchChoices, SearchPage, SearchQuery, SearchRow, Trouble};
pub use times::NextRace;
pub(crate) use times::moment;

use rusqlite::{Connection, functions::FunctionFlags};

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
    let kana = like.chars().map(katakana).collect();
    (like, kana)
}

fn katakana(c: char) -> char {
    match c {
        'ぁ'..='ゖ' => char::from_u32(u32::from(c) + 0x60).unwrap_or(c),
        _ => c,
    }
}

/// 全角と半角の英数字、大文字と小文字、ひらがなとカタカナの違いをなくす
fn fold(text: &str) -> String {
    let narrow = |c| match c {
        '！'..='～' => char::from_u32(u32::from(c) - 0xfee0).unwrap_or(c),
        _ => c,
    };
    text.chars().map(narrow).flat_map(char::to_lowercase).map(katakana).collect()
}

/// 空白で区切った言葉が、すべて入っているか
fn has_words(text: &str, words: &str) -> bool {
    let text = fold(text);
    fold(words).split_whitespace().all(|word| text.contains(word))
}

/// 人が書いた文を探すときに、SQL から使う。文が NULL なら、言葉があるときだけ偽
pub(crate) fn add_functions(conn: &Connection) -> rusqlite::Result<()> {
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_scalar_function("has_words", 2, flags, |ctx| {
        let text: Option<String> = ctx.get(0)?;
        Ok(has_words(text.as_deref().unwrap_or_default(), &ctx.get::<String>(1)?))
    })
}

/// `limit` 件より1件多く読んでおき、続きがあるかを見分ける
fn cut<T>(mut rows: Vec<T>, limit: usize) -> (Vec<T>, bool) {
    let more = rows.len() > limit;
    rows.truncate(limit);
    (rows, more)
}
