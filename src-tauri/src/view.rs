//! 保存したデータを画面に出す命令。サイトには何も送らない。

use crate::clock;
use crate::state::{Answer, AppState, site};
use jiff::civil::Date;
use store::{
    BetType, Comparison, DayDetail, DayMonth, DayRow, MeetingDetail, MemoPage, OddsGaps, OddsHistory,
    PlayerDetail, PlayerFilter, PlayerPage, RaceDetail, RaceKey, RacePage, RunFilter, SearchChoices,
    SearchPage, SearchQuery, TodayView,
};
use tauri::State;

/// 選手の一覧に一度に出す人数。公式の一覧は 424 人だった(2026-12-30)
const PLAYERS: usize = 1000;

/// 選手の画面に、はじめに出す戦績の数
const HISTORY: usize = 50;

pub fn read_date(date: &str) -> Answer<Date> {
    date.parse().map_err(|_| format!("日付が正しくありません: {date}"))
}

pub fn race_key(place: i64, date: &str, race_no: i64) -> Answer<RaceKey> {
    RaceKey::new(place, read_date(date)?, race_no).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn today(state: State<'_, AppState>) -> Answer<TodayView> {
    state.with_store(|s| s.today(clock::now()))
}

#[tauri::command(async)]
pub fn day_months(state: State<'_, AppState>, place: Option<i64>) -> Answer<Vec<DayMonth>> {
    state.with_store(|s| s.day_months(place))
}

#[tauri::command(async)]
pub fn days(state: State<'_, AppState>, place: Option<i64>, month: String) -> Answer<Vec<DayRow>> {
    state.with_store(|s| s.days(place, &month))
}

/// オッズが欠けている日のうち、選んだ範囲のもの
#[tauri::command(async)]
pub fn odds_gaps(state: State<'_, AppState>, place: Option<i64>) -> Answer<OddsGaps> {
    state.with_store(|s| s.odds_gaps(place, clock::now()))
}

/// 集めはじめたのに、結果がそろっていない日
#[tauri::command(async)]
pub fn result_gaps(state: State<'_, AppState>, place: Option<i64>) -> Answer<Vec<DayRow>> {
    state.with_store(|s| s.result_gaps(place, clock::now()))
}

#[tauri::command(async)]
pub fn day(state: State<'_, AppState>, place: i64, date: String) -> Answer<Option<DayDetail>> {
    let date = read_date(&date)?;
    state.with_store(|s| s.day(place, date))
}

/// この日を含む節の、選手ごとの着順
#[tauri::command(async)]
pub fn meeting(state: State<'_, AppState>, place: i64, date: String) -> Answer<Option<MeetingDetail>> {
    let date = read_date(&date)?;
    state.with_store(|s| s.meeting(place, date, clock::now()))
}

#[tauri::command(async)]
pub fn race(
    state: State<'_, AppState>,
    place: i64,
    date: String,
    race_no: i64,
) -> Answer<Option<RaceDetail>> {
    let key = race_key(place, &date, race_no)?;
    state.with_store(|s| s.race(&key))
}

/// 結果のページを、普段のブラウザで開く。開くだけで、アプリからは何も送らない
#[tauri::command(async)]
pub fn open_result_page(place: i64, date: String, race_no: i64) -> Answer<()> {
    let key = race_key(place, &date, race_no)?;
    let page = collector::result_page(&site()?, &key).ok_or("この場のページは分かりません")?;
    open::that_detached(page).map_err(|e| format!("ブラウザを開けませんでした。{e}"))
}

/// 1つの賭式の、すべての買い目のオッズの推移
#[tauri::command(async)]
pub fn odds_history(
    state: State<'_, AppState>,
    place: i64,
    date: String,
    race_no: i64,
    bet: String,
) -> Answer<OddsHistory> {
    let key = race_key(place, &date, race_no)?;
    let known = BetType::ALL.into_iter().find(|b| b.code() == bet);
    let bet = known.ok_or_else(|| format!("賭式が正しくありません: {bet}"))?;
    state.with_store(|s| s.odds_history(&key, bet))
}

#[tauri::command(async)]
pub fn set_memo(
    state: State<'_, AppState>,
    place: i64,
    date: String,
    race_no: i64,
    memo: String,
) -> Answer<()> {
    let key = race_key(place, &date, race_no)?;
    state.with_store(|s| s.set_memo(&key, &memo, clock::now()))
}

#[tauri::command(async)]
pub fn set_player_memo(state: State<'_, AppState>, code: String, memo: String) -> Answer<()> {
    state.with_store(|s| s.set_player_memo(&code, &memo, clock::now()))
}

/// 空白で区切った言葉が、すべて入っているメモ
#[tauri::command(async)]
pub fn memos(state: State<'_, AppState>, words: String) -> Answer<MemoPage> {
    state.with_store(|s| s.memos(&words))
}

#[tauri::command(async)]
pub fn players(state: State<'_, AppState>, filter: PlayerFilter) -> Answer<PlayerPage> {
    state.with_store(|s| s.players(&filter, PLAYERS))
}

#[tauri::command(async)]
pub fn player(
    state: State<'_, AppState>,
    code: String,
    filter: RunFilter,
    all: bool,
) -> Answer<Option<PlayerDetail>> {
    state.with_store(|s| s.player(&code, &filter, (!all).then_some(HISTORY)))
}

/// 2人を、同じ条件で絞って比べる
#[tauri::command(async)]
pub fn compare(
    state: State<'_, AppState>,
    codes: [String; 2],
    filter: RunFilter,
) -> Answer<Option<Comparison>> {
    let [a, b] = &codes;
    if a == b {
        return Err("同じ選手どうしは比べられません".to_owned());
    }
    state.with_store(|s| s.compare([a, b], &filter))
}

#[tauri::command(async)]
pub fn set_favorite(state: State<'_, AppState>, code: String, on: bool) -> Answer<()> {
    state.with_store(|s| s.set_favorite(&code, on, clock::now()))
}

#[tauri::command(async)]
pub fn search_choices(state: State<'_, AppState>) -> Answer<SearchChoices> {
    state.with_store(|s| s.search_choices())
}

#[tauri::command(async)]
pub fn search(state: State<'_, AppState>, query: SearchQuery) -> Answer<SearchPage> {
    state.with_store(|s| s.search(&query))
}

/// 同じ条件で、レースごとに
#[tauri::command(async)]
pub fn search_races(state: State<'_, AppState>, query: SearchQuery) -> Answer<RacePage> {
    state.with_store(|s| s.search_races(&query))
}
