//! 画面と収集から見える振る舞いを、架空の応答で確かめる。

use jiff::civil::{DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use rusqlite::{Connection, types::Value as Sql};
use serde_json::json;
use std::path::{Path, PathBuf};
use store::{RunFilter, Saved, Store, StoreError};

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
    let mut result = fixtures::result(&fixtures::key(2));
    fixtures::add_warning(&mut result, 7);
    store.ingest(&Resource::Result(fixtures::key(2)), &result, later()).unwrap();
    store.set_favorite("0004", true, later()).unwrap();
    store.set_memo(&fixtures::key(1), "展開メモ", later()).unwrap();
    assert!(store.add_alert(&fixtures::key(1), on_race_day(9, 0)).unwrap());

    let before = dump(&db.0);
    assert!(before.iter().all(|(table, rows)| !rows.is_empty() || panic!("{table} が空")));
    let report = store.rebuild().unwrap();

    assert_eq!((report.replayed, report.failed.len()), (9, 0));
    assert_eq!(dump(&db.0), before);
    assert_eq!(count(&db.peek(), "SELECT car_no FROM results WHERE warned"), 7);
    assert_eq!(store.favorites().unwrap(), ["0004"]);
    assert_eq!(store.memo(&fixtures::key(1)).unwrap().as_deref(), Some("展開メモ"));
    assert_eq!(store.alerts(on_race_day(9, 0)).unwrap().len(), 1);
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
    let fetch = |s: &Store, r: Resource, t| s.should_fetch(&r, t).unwrap();

    // 走る前は10分あける。結果は出たら取り直さない
    store.ingest(&Resource::Program(key), &fixtures::program(&key), on_race_day(9, 0)).unwrap();
    assert!(!fetch(&store, Resource::Program(key), on_race_day(9, 9)));
    assert!(fetch(&store, Resource::Program(key), on_race_day(9, 11)));
    ingest_race(&mut store, key, on_race_day(12, 0));
    assert!(!fetch(&store, Resource::Result(key), on_race_day(18, 0)));

    // 翌日に1回だけ確かめて終わり
    let next_day = date(2026, 12, 27).at(8, 0, 0, 0);
    assert!(fetch(&store, Resource::Result(key), next_day));
    store.ingest(&Resource::Result(key), &fixtures::result(&key), next_day).unwrap();
    assert!(!fetch(&store, Resource::Result(key), later()));
}

/// 走り終えたレースは、結果がそろえば、もう変わらない(発走は 10:56。結果は 11:01 から)
#[test]
fn a_finished_race_is_left_alone_for_the_rest_of_the_day() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(1);
    let (info, program, odds) = (Resource::Info(key), Resource::Program(key), Resource::Odds(key));
    let fetch = |s: &Store, r: &Resource, t| s.should_fetch(r, t).unwrap();
    let evening = on_race_day(18, 0);
    let mut early = fixtures::info(&key);
    early["raceWeather"] = json!(null);

    // 結果がまだなければ、走った後に確かめたものも取り直す(遅れや中止かもしれない)
    store.ingest(&info, &fixtures::info(&key), on_race_day(11, 10)).unwrap();
    store.ingest(&odds, &fixtures::odds(), on_race_day(11, 10)).unwrap();
    store.mark_empty(&Resource::Result(key), on_race_day(11, 10)).unwrap();
    assert!(fetch(&store, &info, evening) && fetch(&store, &odds, evening));

    // 走る前に確かめたものは、結果がそろっていても取り直す
    store.ingest(&info, &early, on_race_day(11, 0)).unwrap();
    store.ingest(&program, &fixtures::program(&key), on_race_day(11, 0)).unwrap();
    store.ingest(&odds, &fixtures::odds(), on_race_day(11, 0)).unwrap();
    store.ingest(&Resource::Result(key), &fixtures::result(&key), on_race_day(11, 30)).unwrap();
    for r in [&info, &program, &odds] {
        assert!(fetch(&store, r, evening), "{r}");
    }

    // 走った後に確かめれば終わり。レース情報は、発走時の天候が入るまで取り直す
    store.ingest(&info, &early, on_race_day(11, 1)).unwrap();
    store.ingest(&program, &fixtures::program(&key), on_race_day(11, 1)).unwrap();
    store.ingest(&odds, &fixtures::odds(), on_race_day(11, 1)).unwrap();
    assert!(!fetch(&store, &program, evening) && !fetch(&store, &odds, evening));
    assert!(fetch(&store, &info, evening), "発走時の天候がまだない");
    store.ingest(&info, &fixtures::info(&key), on_race_day(11, 40)).unwrap();
    assert!(!fetch(&store, &info, evening));

    // 翌日には、ほかと同じく1回だけ確かめる
    let next_day = date(2026, 12, 27).at(8, 0, 0, 0);
    for r in [&info, &program, &odds] {
        assert!(fetch(&store, r, next_day), "{r}");
    }

    // 途中の結果のうちは、終わったとみなさない
    let mut partial = fixtures::result(&key);
    fixtures::make_partial(&mut partial);
    store.ingest(&Resource::Result(key), &partial, on_race_day(11, 50)).unwrap();
    for r in [&info, &program, &odds] {
        assert!(fetch(&store, r, evening), "{r}");
    }
    store.ingest(&Resource::Result(key), &fixtures::result(&key), on_race_day(12, 0)).unwrap();
    assert!(!fetch(&store, &odds, evening));

    // 発走が遅れていたと分かれば、その前に確かめたものは取り直す。時刻が分からないときも同じ
    for start in [json!("11:30"), json!(null)] {
        let mut moved = fixtures::info(&key);
        moved["raceStartTime"] = start;
        store.ingest(&info, &moved, on_race_day(12, 0)).unwrap();
        assert!(fetch(&store, &odds, evening), "{moved}");
    }
}

#[test]
fn a_partial_result_is_fetched_again_on_the_same_day() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(1);
    let result = Resource::Result(key);
    ingest_race(&mut store, key, on_race_day(11, 0));
    let mut partial = fixtures::result(&key);
    fixtures::make_partial(&mut partial);
    let fetch = |s: &Store, t| s.should_fetch(&result, t).unwrap();

    store.ingest(&result, &partial, on_race_day(11, 10)).unwrap();
    assert!(!fetch(&store, on_race_day(11, 20)), "10分はあける");
    assert!(fetch(&store, on_race_day(11, 21)));
    // 車がそろっていても、タイムがなければまだ途中
    let mut timeless = fixtures::result(&key);
    timeless["raceResult"][7]["raceTime"] = json!(null);
    store.ingest(&result, &timeless, on_race_day(11, 21)).unwrap();
    assert!(fetch(&store, on_race_day(11, 32)));
    store.ingest(&result, &fixtures::result(&key), on_race_day(11, 32)).unwrap();
    assert!(!fetch(&store, on_race_day(18, 0)), "そろったら、当日は取り直さない");

    // 事故の車にタイムがないのは、ふつうのこと
    let mut accident = fixtures::result(&key);
    fixtures::add_accident(&mut accident, 7);
    store.ingest(&result, &accident, on_race_day(12, 0)).unwrap();
    assert!(!fetch(&store, on_race_day(18, 0)));

    // 開催日より後に取ったものは、欠けていてもそれで終わり
    let next_day = date(2026, 12, 27).at(8, 0, 0, 0);
    store.ingest(&result, &partial, next_day).unwrap();
    assert!(!fetch(&store, later()));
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
    assert!(store.should_fetch(&resource, day(2, 1)).unwrap());
    store.mark_empty(&resource, day(8, 9)).unwrap();
    assert!(!store.should_fetch(&resource, day(30, 9)).unwrap(), "1週間を過ぎたらあきらめる");
}

/// ミッドナイト開催の最終レースは、日付が変わるころに終わる
#[test]
fn midnight_races_are_not_final_until_one_o_clock() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(1);
    let mut info = fixtures::info(&key);
    info["raceStartTime"] = json!("23:57");
    store.ingest(&Resource::Info(key), &info, on_race_day(20, 0)).unwrap();
    let after = |hour, minute| date(2026, 12, 27).at(hour, minute, 0, 0);
    let fetch = |s: &Store, r: &Resource, t| s.should_fetch(r, t).unwrap();

    let result = Resource::Result(key);
    assert!(!fetch(&store, &result, after(0, 1)), "日付が変わっても、まだ走っている");
    assert!(fetch(&store, &result, after(0, 3)));
    store.mark_empty(&result, after(0, 3)).unwrap();
    assert!(!fetch(&store, &result, after(0, 12)));
    assert!(fetch(&store, &result, after(0, 14)), "当日と同じく、10分あけて確かめる");

    let odds = Resource::Odds(key);
    store.ingest(&odds, &fixtures::odds(), after(0, 14)).unwrap();
    store.mark_empty(&result, after(0, 14)).unwrap();
    for r in [&result, &odds] {
        assert!(fetch(&store, r, after(9, 0)), "0時台に取った {r} を、確定とみなさない");
    }
    store.ingest(&odds, &fixtures::odds(), after(1, 0)).unwrap();
    assert!(!fetch(&store, &odds, after(9, 0)));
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

/// 当日に取ったきりのオッズが、公式サイトから消えていることもある。毎回聞きに行かないようにする
#[test]
fn provisional_data_becomes_final_when_it_can_no_longer_be_fetched() {
    let mut store = Store::open_in_memory().unwrap();
    let resource = Resource::Odds(fixtures::key(1));
    store.ingest(&resource, &fixtures::odds(), on_race_day(12, 0)).unwrap();
    let after = |d: i8, hour| date(2026, 12, 26).saturating_add(jiff::Span::new().days(d)).at(hour, 0, 0, 0);

    assert!(store.should_fetch(&resource, after(2, 9)).unwrap());
    store.mark_empty(&resource, after(2, 9)).unwrap();
    assert!(!store.should_fetch(&resource, after(2, 20)).unwrap(), "確かめるのは1日1回");
    assert!(store.should_fetch(&resource, after(40, 9)).unwrap());
    store.mark_empty(&resource, after(40, 9)).unwrap();
    assert!(!store.should_fetch(&resource, after(41, 9)).unwrap());
    assert!(store.latest_raw(&resource).unwrap().is_some());
}

#[test]
fn stats_use_past_runs_without_double_counting() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(1);
    store.ingest(&Resource::Program(key), &fixtures::program(&key), later()).unwrap();
    let only_past = store.player_stats("0004", &RunFilter::default()).unwrap();
    assert_eq!((only_past.runs, only_past.first, only_past.accidents), (2, 0, 1));
    assert_eq!(only_past.avg_race_ms, Some(3755.0), "事故の 0.000 は平均に入れない");

    store.ingest(&Resource::Result(key), &fixtures::result(&key), later()).unwrap();
    // 過去成績と同じレースを収集しても、2走に数えない
    let past = RaceKey::new(3, date(2026, 12, 25), 3).unwrap();
    store.ingest(&Resource::Result(past), &fixtures::result(&past), later()).unwrap();
    let both = store.player_stats("0004", &RunFilter::default()).unwrap();
    assert_eq!((both.runs, both.first), (3, 2));
}

/// 形は実際の応答と同じで、値は架空
#[test]
fn runs_without_a_race_are_not_counted() {
    let mut store = Store::open_in_memory().unwrap();
    let key = fixtures::key(11);
    let mut program = fixtures::program(&key);
    let run = |day: &str, order: &str, accident: Option<&str>, trial: &str, st: Option<&str>| {
        json!({"raceDate": day, "placeCode": 3, "raceNo": 10, "order": order, "accidentName": accident,
            "raceTime": "0.000", "trialTime": trial, "stTime": st})
    };
    // 不成立のレースで事故の付いた走。公式の近10走の数にも入っていない
    let mut fell_in_void = run("2026-12-22", "9", Some("他落"), "3.40", Some("0.15"));
    fell_in_void["materializedName"] = json!("不成立");
    program["latest3List"]["0004"] = json!([
        fell_in_void,
        run("2026-12-25", "0", None, "3.40", Some("0.15")), // 不成立
        run("2026-12-24", "9", Some("欠責"), "0.00", None), // 欠車
        run("2026-12-23", "9", Some("反妨"), "3.50", Some("0.20")), // 走ったうえでの失格
    ]);
    program["latest5WetTrackList"] = json!({});
    store.ingest(&Resource::Program(key), &program, later()).unwrap();
    let mut result = fixtures::result(&key);
    let absent =
        result["raceResult"].as_array().unwrap().iter().position(|r| r["playerCode"] == "0004").unwrap();
    fixtures::add_accident(&mut result, absent);
    result["raceResult"][absent]["accidentName"] = json!("欠責");
    result["raceResult"][absent]["st"] = json!(null);
    store.ingest(&Resource::Result(key), &result, later()).unwrap();

    let stats = store.player_stats("0004", &RunFilter::default()).unwrap();
    assert_eq!((stats.runs, stats.accidents, stats.avg_st_ms), (1, 1, Some(200.0)));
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

#[test]
fn the_text_size_is_remembered_if_it_can_be_chosen() {
    let db = TempDb::new("text-size");
    let store = db.open();
    let size = || store.text_size().unwrap();
    assert_eq!(size().percent, 100);
    assert!(size().choices.is_sorted() && size().choices.contains(&100));
    for percent in size().choices {
        assert!(store.set_text_size(percent).unwrap());
        assert_eq!(size().percent, percent);
    }
    let last = size().percent;
    assert!(!store.set_text_size(0).unwrap());
    assert_eq!(size().percent, last, "選べない大きさでは変えない");
    // 選べる大きさを、後の版で変えたとき
    db.peek().execute("UPDATE settings SET value = '5000' WHERE key = 'text_size'", []).unwrap();
    assert_eq!(size().percent, 100);
}

#[test]
fn settings_have_defaults_and_can_be_changed() {
    let store = Store::open_in_memory().unwrap();
    let read = |s: &Store| (s.keeps_predictions().unwrap(), s.checks_updates().unwrap());
    assert_eq!(read(&store), (false, true));
    store.set_keeps_predictions(true).unwrap();
    store.set_checks_updates(false).unwrap();
    assert_eq!(read(&store), (true, false));
    store.set_keeps_predictions(false).unwrap();
    store.set_checks_updates(true).unwrap();
    assert_eq!(read(&store), (false, true));
}
