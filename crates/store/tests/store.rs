//! 画面と収集から見える振る舞いを、架空の応答で確かめる。

use jiff::civil::{DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use rusqlite::{Connection, types::Value as Sql};
use serde_json::json;
use std::path::{Path, PathBuf};
use store::{Saved, Store, StoreError};

/// 開催日 12/26 の3日後
fn later() -> DateTime {
    date(2026, 12, 29).at(19, 0, 0, 0)
}

fn on_race_day(hour: i8, minute: i8) -> DateTime {
    date(2026, 12, 26).at(hour, minute, 0, 0)
}

/// テストごとに別のファイルを使い、終わったら消す
struct TempDb(PathBuf);

impl TempDb {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("autorace-{}-{name}.db", std::process::id()));
        let db = Self(path);
        db.remove();
        db
    }

    fn open(&self) -> Store {
        Store::open(&self.0).unwrap()
    }

    fn peek(&self) -> Connection {
        Connection::open(&self.0).unwrap()
    }

    fn remove(&self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.0.display()));
        }
    }
}

impl Drop for TempDb {
    fn drop(&mut self) {
        self.remove();
    }
}

fn count(db: &Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |r| r.get(0)).unwrap()
}

const DERIVED: [&str; 11] = [
    "meetings",
    "race_days",
    "races",
    "players",
    "entries",
    "results",
    "lap_positions",
    "payouts",
    "odds_snapshots",
    "win_odds",
    "past_runs",
];

fn dump(path: &Path) -> Vec<(&'static str, Vec<Vec<Sql>>)> {
    let db = Connection::open(path).unwrap();
    DERIVED
        .into_iter()
        .map(|table| {
            let mut stmt = db.prepare(&format!("SELECT * FROM {table} ORDER BY 1, 2, 3")).unwrap();
            let width = stmt.column_count();
            let rows = stmt
                .query_map([], |r| (0..width).map(|i| r.get(i)).collect::<Result<Vec<Sql>, _>>())
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            (table, rows)
        })
        .collect()
}

fn ingest_race(store: &mut Store, key: RaceKey, now: DateTime) {
    for (resource, body) in [
        (Resource::Info(key), fixtures::info(&key)),
        (Resource::Program(key), fixtures::program(&key)),
        (Resource::Result(key), fixtures::result(&key)),
        (Resource::Odds(key), fixtures::odds()),
    ] {
        store.ingest(&resource, &body, now).unwrap();
    }
}

#[test]
fn rebuild_gives_the_same_tables_and_keeps_user_data() {
    let db = TempDb::new("rebuild");
    let mut store = db.open();
    ingest_race(&mut store, fixtures::key(1), later());
    ingest_race(&mut store, fixtures::key(2), later());
    store.set_favorite("0004", true, later()).unwrap();
    store.set_memo(&fixtures::key(1), "展開メモ", later()).unwrap();

    let before = dump(&db.0);
    assert!(before.iter().all(|(table, rows)| !rows.is_empty() || panic!("{table} が空")));
    let report = store.rebuild().unwrap();

    assert_eq!((report.replayed, report.failed.len()), (8, 0));
    assert_eq!(dump(&db.0), before);
    assert_eq!(store.favorites().unwrap(), ["0004"]);
    assert_eq!(store.memo(&fixtures::key(1)).unwrap().as_deref(), Some("展開メモ"));
}

#[test]
fn same_content_is_stored_once() {
    let db = TempDb::new("same");
    let mut store = db.open();
    let resource = Resource::Odds(fixtures::key(1));
    let mut body = fixtures::odds();
    assert_eq!(store.ingest(&resource, &body, later()).unwrap(), Saved::New);
    body["salesInfo"]["updateDate"] = json!("2026-12-30 09:00:00");
    assert_eq!(store.ingest(&resource, &body, date(2026, 12, 30).at(9, 0, 0, 0)).unwrap(), Saved::Unchanged);

    body["tnsOddsList"]["1"] = json!("0.0");
    assert_eq!(store.ingest(&resource, &body, date(2026, 12, 30).at(9, 5, 0, 0)).unwrap(), Saved::New);
    let peek = db.peek();
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM odds_snapshots"), 2);
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM win_odds WHERE car_no = 1 AND win IS NULL"), 1);
}

#[test]
fn dead_heat_and_two_accidents_keep_every_rider() {
    let db = TempDb::new("accidents");
    let mut store = db.open();
    let resource = Resource::Result(fixtures::key(1));
    let mut body = fixtures::result(&fixtures::key(1));
    body["raceResult"][1]["order"] = json!(1);
    fixtures::add_accident(&mut body, 6);
    fixtures::add_accident(&mut body, 7);
    store.ingest(&resource, &body, later()).unwrap();

    let peek = db.peek();
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM results"), 8);
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM results WHERE finish_order = 1"), 2);
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM results WHERE finish_order IS NULL AND api_order = 9"), 2);

    // 訂正で1人減ったら、前の行は残らない
    body["raceResult"].as_array_mut().unwrap().pop();
    store.ingest(&resource, &body, later()).unwrap();
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM results"), 7);
}

#[test]
fn recent_holds_do_not_erase_the_grade() {
    let db = TempDb::new("grade");
    let mut store = db.open();
    store.ingest(&Resource::Info(fixtures::key(1)), &fixtures::info(&fixtures::key(1)), later()).unwrap();
    let recent = json!([{"placeCode": 3, "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26",
        "title": "架空開催", "raceList": [{"raceDate": "2026-12-25", "finalRaceNo": 12}, {"raceDate": "2026-12-26", "finalRaceNo": 0}]}]);
    store.ingest(&Resource::HoldRecent(3), &recent, later()).unwrap();

    let peek = db.peek();
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM meetings WHERE grade_name = '普通開催'"), 1);
    assert_eq!(count(&peek, "SELECT COUNT(*) FROM race_days WHERE final_race_no = 12"), 2);
}

#[test]
fn unreadable_response_is_kept_for_later() {
    let db = TempDb::new("unreadable");
    let mut store = db.open();
    let resource = Resource::Result(fixtures::key(1));
    let changed = json!({"results": []});
    assert!(matches!(store.ingest(&resource, &changed, later()), Err(StoreError::Parse(_))));

    assert_eq!(store.latest_raw(&resource).unwrap(), Some(changed));
    assert!(!store.should_fetch(&resource, later()).unwrap(), "原本があるので取り直さない");
    assert!(!store.needs_rebuild().unwrap(), "同じ版で作り直しても読めない");
    db.peek().execute("UPDATE resource_state SET parsed_by = 0", []).unwrap();
    assert!(store.needs_rebuild().unwrap(), "パーサーの版が変わったら作り直す");
    assert_eq!(store.rebuild().unwrap().failed.len(), 1);
    assert!(!store.needs_rebuild().unwrap());
}

#[test]
fn a_blank_response_does_not_erase_results() {
    let db = TempDb::new("blank");
    let mut store = db.open();
    let resource = Resource::Result(fixtures::key(1));
    store.ingest(&resource, &fixtures::result(&fixtures::key(1)), later()).unwrap();
    let before = dump(&db.0);
    store.ingest(&resource, &json!({"raceResult": [], "refundInfo": []}), later()).unwrap();
    assert_eq!(dump(&db.0), before);
    store.rebuild().unwrap();
    assert_eq!(dump(&db.0), before);
    assert!(!store.should_fetch(&resource, later()).unwrap());
}

#[test]
fn finished_races_are_never_fetched_again() {
    let mut store = Store::open_in_memory().unwrap();
    ingest_race(&mut store, fixtures::key(1), later());
    let next_year = date(2027, 12, 29).at(0, 0, 0, 0);
    for resource in [Resource::Info, Resource::Program, Resource::Result, Resource::Odds] {
        assert!(!store.should_fetch(&resource(fixtures::key(1)), next_year).unwrap());
        assert!(store.should_fetch(&resource(fixtures::key(2)), later()).unwrap(), "未収集なら取る");
    }
}

#[test]
fn race_day_data_is_confirmed_once_afterwards() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(1);
    ingest_race(&mut store, key, on_race_day(12, 0));
    let fetch = |s: &Store, r: Resource, t| s.should_fetch(&r, t).unwrap();

    // 当日は10分あける。結果は出たら取り直さない
    assert!(!fetch(&store, Resource::Program(key), on_race_day(12, 9)));
    assert!(fetch(&store, Resource::Program(key), on_race_day(12, 11)));
    assert!(!fetch(&store, Resource::Result(key), on_race_day(18, 0)));

    // 翌日に1回だけ確かめて終わり
    let next_day = date(2026, 12, 27).at(8, 0, 0, 0);
    assert!(fetch(&store, Resource::Result(key), next_day));
    store.ingest(&Resource::Result(key), &fixtures::result(&key), next_day).unwrap();
    assert!(!fetch(&store, Resource::Result(key), later()));
}

#[test]
fn empty_answers_are_retried_daily_for_a_week() {
    let mut store = Store::open_in_memory().unwrap();
    let resource = Resource::Result(fixtures::key(1));
    let day = |d: i8, hour| date(2026, 12, 26).saturating_add(jiff::Span::new().days(d)).at(hour, 0, 0, 0);

    store.mark_empty(&resource, on_race_day(9, 0)).unwrap();
    assert!(store.should_fetch(&resource, on_race_day(9, 11)).unwrap(), "当日はまだ出ていないだけ");
    store.mark_empty(&resource, day(1, 9)).unwrap();
    assert!(!store.should_fetch(&resource, day(1, 23)).unwrap(), "翌日以降は1日1回");
    assert!(store.should_fetch(&resource, day(2, 0)).unwrap());
    store.mark_empty(&resource, day(8, 9)).unwrap();
    assert!(!store.should_fetch(&resource, day(30, 9)).unwrap(), "1週間を過ぎたらあきらめる");
}

#[test]
fn an_empty_answer_does_not_undo_saved_data() {
    let mut store = Store::open_in_memory().unwrap();
    let resource = Resource::Odds(fixtures::key(1));
    store.ingest(&resource, &fixtures::odds(), later()).unwrap();
    store.mark_empty(&resource, date(2027, 2, 1).at(9, 0, 0, 0)).unwrap();
    assert!(!store.should_fetch(&resource, date(2027, 2, 2).at(9, 0, 0, 0)).unwrap());
    assert!(store.latest_raw(&resource).unwrap().is_some());
}

#[test]
fn stats_use_past_runs_without_double_counting() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(1);
    store.ingest(&Resource::Program(key), &fixtures::program(&key), later()).unwrap();
    let only_past = store.player_stats("0004").unwrap();
    assert_eq!((only_past.runs, only_past.first, only_past.accidents), (2, 0, 1));
    assert_eq!(only_past.avg_race_ms, Some(3755.0), "事故の 0.000 は平均に入れない");

    store.ingest(&Resource::Result(key), &fixtures::result(&key), later()).unwrap();
    // 過去成績と同じレースを収集しても、2走に数えない
    let past = RaceKey::new(3, date(2026, 12, 25), 3).unwrap();
    store.ingest(&Resource::Result(past), &fixtures::result(&past), later()).unwrap();
    let both = store.player_stats("0004").unwrap();
    assert_eq!((both.runs, both.first), (3, 2));
}

#[test]
fn predictions_are_dropped_unless_asked_for() {
    let mut store = Store::open_in_memory().unwrap();
    let (a, b) = (Resource::Odds(fixtures::key(1)), Resource::Odds(fixtures::key(2)));
    store.ingest(&a, &fixtures::odds(), later()).unwrap();
    store.set_keeps_predictions(true).unwrap();
    store.ingest(&b, &fixtures::odds(), later()).unwrap();
    assert!(store.latest_raw(&a).unwrap().unwrap().get("expectInfo").is_none());
    assert!(store.latest_raw(&b).unwrap().unwrap().get("expectInfo").is_some());
}

#[test]
fn favorites_and_memos_can_be_removed() {
    let store = Store::open_in_memory().unwrap();
    store.set_favorite("0001", true, later()).unwrap();
    store.set_favorite("0001", true, later()).unwrap();
    assert_eq!(store.favorites().unwrap().len(), 1);
    store.set_favorite("0001", false, later()).unwrap();
    assert!(store.favorites().unwrap().is_empty());

    store.set_memo(&fixtures::key(1), "a", later()).unwrap();
    store.set_memo(&fixtures::key(1), " 　", later()).unwrap();
    assert_eq!(store.memo(&fixtures::key(1)).unwrap(), None);
}

/// 手元に保存した実際の応答で確かめる。データは配れないので、ふだんは実行しない。
/// `cargo test -p store -- --ignored`
#[test]
#[ignore = "local-samples/responses.json が必要"]
fn real_responses_are_readable() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../local-samples/responses.json");
    let text = std::fs::read_to_string(path).unwrap();
    let samples: std::collections::BTreeMap<String, serde_json::Value> = serde_json::from_str(&text).unwrap();

    let db = TempDb::new("real");
    let mut store = db.open();
    let started = std::time::Instant::now();
    for (name, body) in &samples {
        store.ingest(&name.parse().unwrap(), body, later()).unwrap();
    }
    println!("{} 件を {:?} で保存", samples.len(), started.elapsed());
    let before = dump(&db.0);
    for (table, rows) in &before {
        println!("{table}: {}", rows.len());
    }
    assert!(store.rebuild().unwrap().failed.is_empty());
    assert_eq!(dump(&db.0), before);
}
