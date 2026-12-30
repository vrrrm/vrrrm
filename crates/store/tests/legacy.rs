//! 旧アプリの DB を架空のデータで作り、取り込みを確かめる。

use jiff::civil::{DateTime, date};
use parse::{BetType, RaceKey, Resource, fixtures};
use rusqlite::{Connection, params};
use serde_json::Value;
use std::path::{Path, PathBuf};
use store::{Imported, Legacy, Store, StoreError};

/// 旧アプリ 0.1.6 の表。使わない列は省いてある
const FIRST_TABLES: &str = "
    CREATE TABLE holds (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, period_start TEXT, period_end TEXT,
        paragraphday INTEGER, grade_name TEXT, title TEXT, nighter_name TEXT, PRIMARY KEY (place_code, race_date));
    CREATE TABLE programs (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        json TEXT NOT NULL, fetched_at TEXT NOT NULL, PRIMARY KEY (place_code, race_date, race_no));
    CREATE TABLE race_results (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        ord INTEGER NOT NULL, car_no INTEGER, player_code TEXT, player_name TEXT, race_time TEXT, st TEXT,
        accident_name TEXT, foul_code TEXT, fetched_at TEXT NOT NULL, PRIMARY KEY (place_code, race_date, race_no, ord));
    CREATE TABLE race_infos (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        race_name TEXT, race_class TEXT, distance INTEGER, weather TEXT, race_weather TEXT, temp TEXT, humid TEXT,
        roadtemp TEXT, situation_code INTEGER, race_start_time TEXT, final_race_no INTEGER, grade_name TEXT, title TEXT,
        paragraphday INTEGER, fetched_at TEXT NOT NULL, PRIMARY KEY (place_code, race_date, race_no));
    CREATE TABLE players (player_code TEXT PRIMARY KEY, player_name TEXT, player_name_kana TEXT, place_code INTEGER,
        fetched_at TEXT NOT NULL);";
const LATER_TABLES: &str = "
    CREATE TABLE race_refunds (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        bet_type TEXT NOT NULL, seq INTEGER NOT NULL, combo TEXT, finish_order INTEGER, refund INTEGER,
        popularity INTEGER, votes TEXT, type_code INTEGER, type_name TEXT, fetched_at TEXT NOT NULL,
        PRIMARY KEY (place_code, race_date, race_no, bet_type, seq));
    CREATE TABLE race_odds (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        bet_type TEXT NOT NULL, seq INTEGER NOT NULL, combo TEXT NOT NULL, odds TEXT NOT NULL, sort_odds REAL NOT NULL,
        fetched_at TEXT NOT NULL, PRIMARY KEY (place_code, race_date, race_no, bet_type, combo));
    CREATE TABLE race_odds_meta (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        sales_json TEXT, expect_json TEXT, pop_json TEXT, player_stats_json TEXT, comment TEXT, fetched_at TEXT NOT NULL,
        PRIMARY KEY (place_code, race_date, race_no));
    CREATE TABLE player_favorites (player_code TEXT PRIMARY KEY, created_at TEXT NOT NULL);
    CREATE TABLE race_memos (place_code INTEGER NOT NULL, race_date TEXT NOT NULL, race_no INTEGER NOT NULL,
        memo TEXT NOT NULL, updated_at TEXT NOT NULL, PRIMARY KEY (place_code, race_date, race_no));";

const DAY: &str = "2026-12-26";
/// 開催日の夜と、翌朝
const NIGHT: &str = "2026-12-26 21:00:00";

fn now() -> DateTime {
    date(2026, 12, 30).at(12, 0, 0, 0)
}

struct OldApp {
    path: PathBuf,
    db: Connection,
}

impl OldApp {
    fn new(name: &str, tables: &[&str]) -> Self {
        let path = std::env::temp_dir().join(format!("legacy-{name}-{}.db", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let db = Connection::open(&path).unwrap();
        db.pragma_update(None, "journal_mode", "WAL").unwrap();
        for sql in tables {
            db.execute_batch(sql).unwrap();
        }
        Self { path, db }
    }

    fn full(name: &str) -> Self {
        Self::new(name, &[FIRST_TABLES, LATER_TABLES])
    }

    fn open(&self) -> Legacy {
        Legacy::open(&self.path).unwrap()
    }

    fn favorite(&self, code: &str) {
        self.db.execute("INSERT INTO player_favorites VALUES (?1, '2026-11-10 08:00:00')", [code]).unwrap();
    }

    fn memo(&self, race_no: i64, memo: &str) {
        self.db
            .execute("INSERT INTO race_memos VALUES (3, ?1, ?2, ?3, ?4)", (DAY, race_no, memo, NIGHT))
            .unwrap();
    }

    fn hold(&self) {
        self.db
            .execute(
                "INSERT INTO holds VALUES (3, ?1, '2026-12-24', '2026-12-26', 3, '普通開催', '架空開催', NULL)",
                [DAY],
            )
            .unwrap();
    }

    fn info(&self, race_no: i64) {
        self.db
            .execute(
                "INSERT INTO race_infos VALUES (3, ?1, ?2, '架空特別', '3', 3100, '晴', '', '2.0', '33.0', '3.0', 0,
                    '10:56', 12, '', '架空開催', 3, ?3)",
                (DAY, race_no, NIGHT),
            )
            .unwrap();
    }

    fn program(&self, race_no: i64, body: &Value, at: &str) {
        self.db
            .execute("INSERT INTO programs VALUES (3, ?1, ?2, ?3, ?4)", (DAY, race_no, body.to_string(), at))
            .unwrap();
    }

    /// 旧アプリと同じ壊し方で残す。着順が主キーなので、同じ着順の選手は後の1人だけになる
    fn result(&self, race_no: i64, body: &Value) {
        let text = |v: &Value| match v {
            Value::Null => String::new(),
            Value::String(s) => s.clone(),
            other => other.to_string(),
        };
        for r in body["raceResult"].as_array().unwrap() {
            self.db
                .execute(
                    "INSERT OR REPLACE INTO race_results VALUES (3, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                    params![
                        DAY,
                        race_no,
                        r["order"].as_i64(),
                        r["carNo"].as_i64(),
                        text(&r["playerCode"]),
                        text(&r["playerName"]),
                        text(&r["raceTime"]),
                        text(&r["st"]),
                        r["accidentName"].as_str(),
                        text(&r["foulCode"]),
                        NIGHT
                    ],
                )
                .unwrap();
        }
        for (bet, group) in body["refundInfo"].as_object().unwrap() {
            let Some(list) = group["list"].as_array() else { continue };
            for (seq, item) in list.iter().enumerate() {
                let cars: Vec<String> = ["carNo", "1thCarNo", "2thCarNo", "3thCarNo"]
                    .iter()
                    .filter_map(|k| item[*k].as_i64())
                    .map(|n| n.to_string())
                    .collect();
                self.db
                    .execute(
                        "INSERT INTO race_refunds VALUES (3, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 0, '通常', ?10)",
                        params![
                            DAY,
                            race_no,
                            bet,
                            seq as i64,
                            cars.join("-"),
                            item["order"].as_i64(),
                            item["refund"].as_i64(),
                            item["pop"].as_i64(),
                            item["refundVotes"].as_str(),
                            NIGHT
                        ],
                    )
                    .unwrap();
            }
        }
    }

    fn odds_row(&self, race_no: i64, bet: &str, combo: &str, odds: &str) {
        self.db
            .execute(
                "INSERT INTO race_odds VALUES (3, ?1, ?2, ?3, 0, ?4, ?5, 0, ?6)",
                (DAY, race_no, bet, combo, odds, NIGHT),
            )
            .unwrap();
    }

    fn odds(&self, race_no: i64, body: &Value) {
        fn walk(app: &OldApp, no: i64, bet: &str, node: &Value, path: &str) {
            match node {
                Value::Object(m) if m.contains_key("min") => {
                    let end = |k: &str| m[k].as_str().unwrap_or("0");
                    app.odds_row(no, bet, path, &format!("{}-{}", end("min"), end("max")));
                }
                Value::Object(m) => {
                    for (car, child) in m {
                        let path = if path.is_empty() { car.clone() } else { format!("{path}-{car}") };
                        walk(app, no, bet, child, &path);
                    }
                }
                Value::String(s) => app.odds_row(no, bet, path, s),
                _ => {}
            }
        }
        for bet in BetType::ALL {
            walk(self, race_no, bet.code(), &body[format!("{}OddsList", bet.code())], "");
        }
        self.db
            .execute(
                "INSERT INTO race_odds_meta VALUES (3, ?1, ?2, ?3, ?4, NULL, NULL, '架空の講評', ?5)",
                (DAY, race_no, body["salesInfo"].to_string(), body["expectInfo"].to_string(), NIGHT),
            )
            .unwrap();
    }

    /// 1レース分をすべて入れる
    fn race(&self, race_no: i64) {
        let key = fixtures::key(race_no);
        self.info(race_no);
        self.program(race_no, &fixtures::program(&key), NIGHT);
        self.result(race_no, &fixtures::result(&key));
        self.odds(race_no, &fixtures::odds());
    }
}

impl Drop for OldApp {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
    }
}

fn official(store: &mut Store, key: RaceKey, at: DateTime) {
    store.ingest(&Resource::Info(key), &fixtures::info(&key), at).unwrap();
    store.ingest(&Resource::Program(key), &fixtures::program(&key), at).unwrap();
    store.ingest(&Resource::Result(key), &fixtures::result(&key), at).unwrap();
    store.ingest(&Resource::Odds(key), &fixtures::odds(), at).unwrap();
}

#[test]
fn favorites_and_memos_move() {
    let old = OldApp::full("user");
    old.favorite("0001");
    old.favorite("0002");
    old.memo(1, "旧のメモ");
    old.memo(2, "旧のメモ2");
    old.memo(3, "同じメモ");
    let mut s = Store::open_in_memory().unwrap();
    s.set_favorite("0002", true, now()).unwrap();
    s.set_memo(&fixtures::key(2), "新しいメモ", now()).unwrap();
    s.set_memo(&fixtures::key(3), "同じメモ", now()).unwrap();

    let done = s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!(done, Imported { favorites: 1, memos: 1, other_memos: 1, ..Imported::default() });
    assert_eq!(s.favorites().unwrap(), ["0001", "0002"]);
    let memo = |s: &Store, no| s.memo(&fixtures::key(no)).unwrap();
    assert_eq!(memo(&s, 1).as_deref(), Some("旧のメモ"));
    assert_eq!(memo(&s, 2).as_deref(), Some("新しいメモ"), "新しいアプリのメモは変えない");

    // もう一度実行しても増えず、作り直しても消えない
    let again = s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!((again.favorites, again.memos), (0, 0));
    s.rebuild().unwrap();
    assert_eq!((s.favorites().unwrap().len(), memo(&s, 1).as_deref()), (2, Some("旧のメモ")));
}

#[test]
fn races_look_the_same_as_collected_ones() {
    let old = OldApp::full("races");
    old.hold();
    old.race(1);
    let key = fixtures::key(1);
    let mut s = Store::open_in_memory().unwrap();
    let done = s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!(done, Imported { programs: 1, results: 1, odds: 1, ..Imported::default() });

    let mut new = Store::open_in_memory().unwrap();
    official(&mut new, key, now());
    let (got, want) = (s.race(&key).unwrap().unwrap(), new.race(&key).unwrap().unwrap());
    assert!(got.imported && !want.imported);
    assert_eq!((&got.entries, &got.results, &got.payouts), (&want.entries, &want.results, &want.payouts));
    let (odds, official_odds) = (got.odds.unwrap(), want.odds.unwrap());
    assert_eq!(odds.bets, official_odds.bets);
    assert_eq!(odds.checked_at, "2026-12-26T21:00:00", "旧アプリで取った時刻");
    assert_eq!(
        (got.race_name, got.distance_m, got.start_time),
        (want.race_name, want.distance_m, want.start_time)
    );

    let d = s.day(3, date(2026, 12, 26)).unwrap().unwrap().day;
    assert_eq!((d.title.as_deref(), d.grade_name.as_deref()), (Some("架空開催"), Some("普通開催")));
    assert_eq!((d.day_no, d.final_race_no, d.results), (Some(3), Some(12), 1));

    // 原本に入っているので、作り直しても同じ
    s.rebuild().unwrap();
    assert_eq!(s.race(&key).unwrap().unwrap().results, want.results);
}

#[test]
fn blanks_of_the_old_app_are_not_taken_as_values() {
    let old = OldApp::full("blank");
    old.hold();
    old.info(1);
    old.db.execute("UPDATE race_infos SET distance = 0, temp = '', paragraphday = 0", []).unwrap();
    // 5号車が欠車、6号車は票がない
    for (bet, combo, odds) in
        [("tns", "4", "1.5"), ("fns", "4", "1.0-1.2"), ("fns", "5", "0-0"), ("fns", "6", "0.0-0.0")]
    {
        old.odds_row(1, bet, combo, odds);
    }
    let at = (DAY, NIGHT);
    old.db
        .execute("INSERT INTO race_odds_meta VALUES (3, ?1, 1, NULL, NULL, NULL, NULL, NULL, ?2)", at)
        .unwrap();
    let mut s = Store::open_in_memory().unwrap();
    s.import_legacy(&old.open(), true, now()).unwrap();

    let r = s.race(&fixtures::key(1)).unwrap().unwrap();
    assert_eq!((r.distance_m, r.before.temp, r.at_start.weather), (None, None, None));
    assert_eq!(r.before.situation, None, "0 は、良とも未発表とも取れる");
    assert_eq!(s.day(3, date(2026, 12, 26)).unwrap().unwrap().day.day_no, Some(3));
    let place = &r.odds.unwrap().bets[1];
    let rows: Vec<_> = place.odds.iter().map(|o| (o.cars[0], o.low, o.high)).collect();
    assert_eq!(rows, [(4, Some(1.0), Some(1.2)), (6, None, None)]);
}

#[test]
fn what_the_new_app_collected_wins() {
    let old = OldApp::full("wins");
    old.hold();
    old.race(1);
    old.race(2);
    let key = fixtures::key(1);
    let mut s = Store::open_in_memory().unwrap();
    official(&mut s, key, now());
    let before = s.race(&key).unwrap();
    let done = s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!((done.programs, done.results, done.odds), (1, 1, 1), "2R だけ");
    assert_eq!(s.race(&key).unwrap(), before);
    let again = s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!((again.programs, again.results, again.odds), (0, 0, 0));
}

/// 欠けた項目を補えるように、次にその日を集めるときに一度だけ取り直す
#[test]
fn incomplete_races_are_fetched_once_more() {
    let old = OldApp::full("refetch");
    old.hold();
    let key = fixtures::key(1);
    let mut body = fixtures::result(&key);
    // 事故が2人。旧アプリでは1人が消える
    fixtures::add_accident(&mut body, 6);
    fixtures::add_accident(&mut body, 7);
    old.result(1, &body);
    old.program(1, &fixtures::program(&key), "2026-12-27 09:00:00");
    let mut s = Store::open_in_memory().unwrap();
    s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!(s.race(&key).unwrap().unwrap().results.len(), 7);

    assert!(s.should_fetch(&Resource::Result(key), now()).unwrap());
    assert!(
        !s.should_fetch(&Resource::Program(key), now()).unwrap(),
        "応答がそのまま残っていた出走表は取り直さない"
    );
    s.ingest(&Resource::Result(key), &body, now()).unwrap();
    let r = s.race(&key).unwrap().unwrap();
    assert_eq!((r.results.len(), r.imported), (8, false));
    assert!(!s.should_fetch(&Resource::Result(key), now()).unwrap());
    s.rebuild().unwrap();
    assert_eq!(s.race(&key).unwrap().unwrap().results.len(), 8);
}

#[test]
fn older_data_does_not_overwrite_newer_data() {
    let old = OldApp::full("order");
    old.db
        .execute("INSERT INTO players VALUES ('0001', '架空　旧姓', 'カクウ　キュウセイ', 2, ?1)", [NIGHT])
        .unwrap();
    old.db
        .execute("INSERT INTO players VALUES ('0099', '架空　引退', 'カクウ　インタイ', 2, ?1)", [NIGHT])
        .unwrap();
    old.favorite("0099");
    old.program(2, &fixtures::program(&fixtures::key(2)), NIGHT);
    let mut s = Store::open_in_memory().unwrap();
    let mut newer = fixtures::program(&fixtures::key(1));
    newer["playerList"][0]["playerName"] = "架空　新姓".into();
    s.ingest(&Resource::Program(fixtures::key(1)), &newer, now()).unwrap();
    s.import_legacy(&old.open(), true, now()).unwrap();

    let p = s.player("0001").unwrap().unwrap().player;
    assert_eq!((p.name.as_str(), p.home_place), ("架空　新姓", Some(3)));
    assert_eq!(p.kana.as_deref(), Some("カクウ　キュウセイ"), "新しい側にない項目は補う");
    let favorites = s.players("", true, 10).unwrap().players;
    assert_eq!(favorites[0].name, "架空　引退", "お気に入りの名前が分かる");
}

#[test]
fn broken_rows_are_skipped_and_counted() {
    let old = OldApp::full("broken");
    old.favorite("0001");
    old.program(1, &Value::Null, NIGHT);
    old.db.execute("UPDATE programs SET json = '{壊れた'", []).unwrap();
    old.program(2, &fixtures::program(&fixtures::key(2)), NIGHT);
    // 知らない場と、日付でない日付
    old.db.execute("INSERT INTO programs VALUES (8, ?1, 1, '{}', ?2)", (DAY, NIGHT)).unwrap();
    old.db.execute("INSERT INTO race_memos VALUES (3, 'いつか', 1, 'メモ', ?1)", [NIGHT]).unwrap();
    let mut s = Store::open_in_memory().unwrap();
    let done = s.import_legacy(&old.open(), true, now()).unwrap();
    assert_eq!((done.favorites, done.programs, done.memos), (1, 1, 0));
    // 場 8 のレースは、レース情報と出走表の両方で数える
    assert_eq!(done.unreadable, 4);
}

#[test]
fn official_predictions_follow_the_setting() {
    let old = OldApp::full("predictions");
    old.odds(1, &fixtures::odds());
    let resource = Resource::Odds(fixtures::key(1));
    let mut s = Store::open_in_memory().unwrap();
    s.import_legacy(&old.open(), true, now()).unwrap();
    let body = s.latest_raw(&resource).unwrap().unwrap();
    assert!(body.get("comment").is_none() && body.get("expectInfo").is_none());

    let mut s = Store::open_in_memory().unwrap();
    s.set_keeps_predictions(true).unwrap();
    s.import_legacy(&old.open(), true, now()).unwrap();
    let body = s.latest_raw(&resource).unwrap().unwrap();
    assert_eq!(
        (&body["comment"], &body["expectInfo"]),
        (&"架空の講評".into(), &fixtures::odds()["expectInfo"])
    );
}

#[test]
fn races_can_be_left_out() {
    let old = OldApp::full("without");
    old.hold();
    old.race(1);
    old.favorite("0001");
    let summary = old.open().summary().unwrap();
    assert_eq!((summary.favorites, summary.programs, summary.results, summary.odds), (1, 1, 1, 1));
    assert_eq!((summary.first_date.as_deref(), summary.last_date.as_deref()), (Some(DAY), Some(DAY)));
    let mut s = Store::open_in_memory().unwrap();
    let done = s.import_legacy(&old.open(), false, now()).unwrap();
    assert_eq!(done, Imported { favorites: 1, ..Imported::default() });
    assert!(s.race(&fixtures::key(1)).unwrap().is_none());
}

#[test]
fn the_first_version_has_fewer_tables() {
    let old = OldApp::new("first", &[FIRST_TABLES]);
    old.hold();
    old.result(1, &serde_json::json!({"raceResult": fixtures::result(&fixtures::key(1))["raceResult"], "refundInfo": {}}));
    let legacy = old.open();
    assert_eq!((legacy.summary().unwrap().favorites, legacy.summary().unwrap().results), (0, 1));
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.import_legacy(&legacy, true, now()).unwrap().results, 1);
}

#[test]
fn the_old_file_is_not_changed() {
    let old = OldApp::full("readonly");
    old.race(1);
    old.memo(1, "メモ");
    // 旧アプリが開いたままで、まだ本体に書き戻していない内容も読める
    let read = |path: &Path| std::fs::read(path).unwrap();
    let wal = PathBuf::from(format!("{}-wal", old.path.display()));
    let before = (read(&old.path), read(&wal));
    let mut s = Store::open_in_memory().unwrap();
    assert_eq!(s.import_legacy(&old.open(), true, now()).unwrap().memos, 1);
    assert!(before == (read(&old.path), read(&wal)), "旧アプリの DB が変わった");
}

/// 書き込める形で開くと、閉じるときに途中の内容が本体へ書き戻される
#[test]
fn leftovers_of_a_crashed_app_are_read_but_not_written_back() {
    let old = OldApp::full("crashed");
    old.memo(1, "メモ");
    let copy = OldApp {
        path: std::env::temp_dir().join(format!("legacy-copy-{}.db", std::process::id())),
        db: Connection::open_in_memory().unwrap(),
    };
    let wal = |p: &Path| PathBuf::from(format!("{}-wal", p.display()));
    std::fs::copy(&old.path, &copy.path).unwrap();
    std::fs::copy(wal(&old.path), wal(&copy.path)).unwrap();
    let read = |p: &Path| (std::fs::read(p).unwrap(), std::fs::read(wal(p)).unwrap());
    let before = read(&copy.path);
    assert!(!before.1.is_empty(), "まだ本体に書き戻していない内容がある");

    let mut s = Store::open_in_memory().unwrap();
    let legacy = copy.open();
    assert_eq!(s.import_legacy(&legacy, true, now()).unwrap().memos, 1);
    drop(legacy);
    assert!(before == read(&copy.path), "旧アプリの DB が変わった");
}

#[test]
fn other_files_are_refused() {
    let dir = std::env::temp_dir();
    let missing = dir.join(format!("legacy-missing-{}.db", std::process::id()));
    assert!(matches!(Legacy::open(&missing), Err(StoreError::NoFile(_))));
    assert!(!missing.exists(), "空の DB を作らない");

    let text = dir.join(format!("legacy-text-{}.db", std::process::id()));
    std::fs::write(&text, "これは DB ではありません".repeat(100)).unwrap();
    assert!(matches!(Legacy::open(&text), Err(StoreError::NotLegacy(_))));
    std::fs::remove_file(&text).unwrap();

    let other = OldApp::new("other", &["CREATE TABLE a (x)"]);
    assert!(matches!(Legacy::open(&other.path), Err(StoreError::NotLegacy(_))));
}
