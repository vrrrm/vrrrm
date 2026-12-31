//! 投票の締切の前に、Windows の通知で知らせる。いつ知らせるかは store が決める。
//! 保存してある時刻だけを見て、公式サイトには何も送らない。

use crate::clock;
use crate::state::{Answer, AppState};
use crate::view::race_key;
use jiff::civil::DateTime;
use serde::Serialize;
use std::{thread, time::Duration};
use store::{AlertRow, AlertView, RaceKey};
use tauri::{AppHandle, Emitter, Manager, State};

/// 知らせる時刻になったかを確かめる間隔
const CHECK: Duration = Duration::from_secs(5);

/// 通知を押したときに開くレース。画面の `RaceRef` と同じ形
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct RaceRef {
    place: u8,
    date: String,
    race_no: u8,
}

#[tauri::command(async)]
pub fn alerts(state: State<'_, AppState>) -> Answer<AlertView> {
    let mut view = state.with_store(|s| s.alert_view(clock::now()))?;
    view.error = state.alert_error();
    Ok(view)
}

#[tauri::command(async)]
pub fn add_alert(state: State<'_, AppState>, place: i64, date: String, race_no: i64) -> Answer<()> {
    let key = race_key(place, &date, race_no)?;
    if state.with_store(|s| s.add_alert(&key, clock::now()))? {
        Ok(())
    } else {
        Err("締切の時刻が分からないか、もう締め切っています".to_owned())
    }
}

#[tauri::command(async)]
pub fn remove_alert(state: State<'_, AppState>, place: i64, date: String, race_no: i64) -> Answer<()> {
    let key = race_key(place, &date, race_no)?;
    state.with_store(|s| s.remove_alert(&key))
}

#[tauri::command(async)]
pub fn set_alert_minutes(state: State<'_, AppState>, minutes: i64) -> Answer<()> {
    if state.with_store(|s| s.set_alert_minutes(minutes))? {
        Ok(())
    } else {
        Err(format!("{minutes} 分前は選べません"))
    }
}

/// 通知が出るかを、人が確かめるためのもの
#[tauri::command(async)]
pub fn try_alert(app: AppHandle, state: State<'_, AppState>) -> Answer<()> {
    let shown = show(&app, "vrrrm からの試しの通知です", "締切の前にも、このように知らせます。", "", None);
    state.set_alert_error(shown.clone().err());
    shown
}

/// アプリを開いている間、知らせる時刻を待つ
pub fn start(app: AppHandle) {
    thread::spawn(move || {
        loop {
            thread::sleep(CHECK);
            notify_due(&app);
        }
    });
}

fn notify_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let now = clock::now();
    // データを開けないときは、画面がその理由を出している
    for row in state.with_store(|s| s.due_alerts(now)).unwrap_or_default() {
        let Ok(race) = race_key(row.place, &row.date, row.race_no) else { continue };
        // 先に印を付ける。通知を出せなくても、同じものを何度も試さない
        if state.with_store(|s| s.mark_alerted(&race, now)).is_err() {
            continue;
        }
        let (title, times, note) = words(&row, now);
        state.set_alert_error(show(app, &title, &times, &note, Some(race)).err());
        let _ = app.emit("alerts", ());
    }
}

/// 通知の見出しと、2行の説明
fn words(row: &AlertRow, now: DateTime) -> (String, String, String) {
    let clock = |at: &Option<String>| at.as_deref().and_then(|t| t.get(11..16)).unwrap_or("--:--").to_owned();
    let left = row.close_at.as_ref().and_then(|t| t.parse::<DateTime>().ok()).map_or(0, |close| {
        // 数秒おきに確かめるので、少し遅れる。切り上げて、選んだ分の数に合わせる
        (close.duration_since(now).as_secs() + 59) / 60
    });
    let name = row.race_name.as_deref().unwrap_or_default();
    // 前の日に確かめたままの時刻なら、そのことが分かるようにする
    let day = row.checked_at.as_deref().and_then(|t| t.parse::<DateTime>().ok()).map(DateTime::date);
    let day = day.filter(|d| d.to_string() != row.date).map(|d| format!("{}/{} ", d.month(), d.day()));
    (
        format!("{} {}R の締切まで {left} 分", place_name(row.place), row.race_no),
        format!("締切 {} / 発走 {} {name}", clock(&row.close_at), clock(&row.start_at)).trim().to_owned(),
        format!(
            "{}{} に確かめた時刻です。その後に変わっていることがあります。",
            day.unwrap_or_default(),
            clock(&row.checked_at)
        ),
    )
}

fn place_name(code: i64) -> String {
    match code {
        2 => "川口".to_owned(),
        3 => "伊勢崎".to_owned(),
        4 => "浜松".to_owned(),
        5 => "飯塚".to_owned(),
        6 => "山陽".to_owned(),
        _ => format!("場{code}"),
    }
}

/// 押すとアプリの窓を出し、`race` があればそのレースを開く
#[cfg(windows)]
fn show(app: &AppHandle, title: &str, line1: &str, line2: &str, race: Option<RaceKey>) -> Answer<()> {
    use tauri_winrt_notification::Toast;
    // 通知は、スタートメニューに登録した ID の名前で出る。インストールしていない開発版は、登録済みのものを借りる
    let id = if cfg!(debug_assertions) { Toast::POWERSHELL_APP_ID } else { &app.config().identifier };
    let app = app.clone();
    Toast::new(id)
        .title(title)
        .text1(line1)
        .text2(line2)
        .on_activated(move |_| {
            open(&app, race);
            Ok(())
        })
        .show()
        .map_err(|e| format!("Windows の通知を出せませんでした: {e}"))
}

#[cfg(not(windows))]
fn show(_: &AppHandle, _: &str, _: &str, _: &str, _: Option<RaceKey>) -> Answer<()> {
    Err("通知は Windows でだけ使えます".to_owned())
}

#[cfg_attr(not(windows), allow(dead_code))]
fn open(app: &AppHandle, race: Option<RaceKey>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    if let Some(race) = race {
        let race = RaceRef { place: race.place, date: race.date.to_string(), race_no: race.race_no };
        let _ = app.emit("open-race", race);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn the_words_say_how_long_is_left() {
        let mut row = AlertRow {
            place: 2,
            date: "2026-12-26".to_owned(),
            race_no: 11,
            race_name: Some("架空特別".to_owned()),
            start_at: Some("2026-12-26T16:41:00".to_owned()),
            close_at: Some("2026-12-26T16:39:00".to_owned()),
            checked_at: Some("2026-12-26T16:20:31".to_owned()),
            notified_at: None,
        };
        let at = |minute, second| date(2026, 12, 26).at(16, minute, second, 0);
        let title = |minute, second| words(&row, at(minute, second)).0;
        assert_eq!(title(34, 0), "川口 11R の締切まで 5 分");
        assert_eq!(title(34, 4), "川口 11R の締切まで 5 分", "数秒の遅れは切り上げる");
        assert_eq!(title(38, 1), "川口 11R の締切まで 1 分");
        let (_, times, note) = words(&row, at(34, 0));
        assert_eq!(times, "締切 16:39 / 発走 16:41 架空特別");
        assert!(note.starts_with("16:20 に確かめた時刻です。"));
        row.checked_at = Some("2026-12-25T21:05:00".to_owned());
        assert!(words(&row, at(34, 0)).2.starts_with("12/25 21:05 に確かめた時刻です。"));
    }
}
