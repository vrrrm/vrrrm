//! 収集の依頼と送信の記録。アプリの開き直しと、2つの接続からの書き込みを確かめる。

use jiff::civil::{DateTime, date};
use parse::{Resource, fixtures};
use rusqlite::Connection;
use std::path::PathBuf;
use store::{Job, Priority, QueueCounts, Store};

struct TempDb(PathBuf);

impl TempDb {
    fn new(name: &str) -> Self {
        let db = Self(std::env::temp_dir().join(format!("autorace-q-{}-{name}.db", std::process::id())));
        db.remove();
        db
    }

    fn open(&self) -> Store {
        Store::open(&self.0).unwrap()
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

fn at(day: i8, hour: i8, minute: i8) -> DateTime {
    date(2026, 12, day).at(hour, minute, 0, 0)
}

fn jobs(names: &[&str]) -> Vec<Job> {
    names.iter().map(|n| n.parse().unwrap()).collect()
}

/// 列の先頭から順に終わらせ、その順番を返す
fn drain(store: &Store) -> Vec<String> {
    let mut order = Vec::new();
    while let Some(task) = store.next_task(false).unwrap() {
        order.push(task.job.to_string());
        store.finish_task(task.id).unwrap();
    }
    order
}

#[test]
fn order_is_urgency_then_request_order() {
    let db = TempDb::new("order");
    let mut s = db.open();
    s.enqueue(&jobs(&["day/3/2026-12-24", "day/3/2026-12-25"]), Priority::Past, false).unwrap();
    s.enqueue(&jobs(&["today"]), Priority::Today, false).unwrap();
    s.enqueue(&jobs(&["odds/3/2026-12-26/1"]), Priority::Screen, false).unwrap();
    // 待っている依頼を急ぎで頼み直すと、増えずに前へ出る
    s.enqueue(&jobs(&["day/3/2026-12-25"]), Priority::Screen, true).unwrap();
    assert_eq!(s.queue_counts().unwrap().queued, 4);
    drop(s);

    let s = db.open();
    assert!(s.next_task(true).unwrap().is_some_and(|t| t.force));
    assert_eq!(drain(&s), ["day/3/2026-12-25", "odds/3/2026-12-26/1", "today", "day/3/2026-12-24"]);
}

#[test]
fn a_failed_task_goes_to_the_back() {
    let db = TempDb::new("back");
    let mut s = db.open();
    s.enqueue(&jobs(&["info/3/2026-12-26/1", "info/3/2026-12-26/2"]), Priority::Past, false).unwrap();
    let first = s.next_task(false).unwrap().unwrap();
    s.fail_task(first.id, "一時的な失敗", false).unwrap();
    let second = s.next_task(false).unwrap().unwrap();
    assert_ne!(first.id, second.id);
    s.fail_task(second.id, "直らない失敗", true).unwrap();
    assert_eq!(s.next_task(false).unwrap().unwrap().attempts, 1);
    assert_eq!(s.failures(10).unwrap(), [("info/3/2026-12-26/2".to_owned(), "直らない失敗".to_owned())]);
}

#[test]
fn progress_is_counted_per_run() {
    let db = TempDb::new("progress");
    let mut s = db.open();
    s.enqueue(&jobs(&["day/3/2026-12-24"]), Priority::Past, false).unwrap();
    let task = s.next_task(false).unwrap().unwrap();
    s.expand_task(task.id, &jobs(&["info/3/2026-12-24/1", "info/3/2026-12-24/2"])).unwrap();
    s.enqueue(&jobs(&["today"]), Priority::Today, false).unwrap();
    assert_eq!(s.queue_counts().unwrap(), QueueCounts { queued: 3, done: 1, failed: 0 });
    drain(&s);
    s.enqueue(&jobs(&["today"]), Priority::Today, false).unwrap();
    assert_eq!(s.queue_counts().unwrap(), QueueCounts { queued: 1, done: 0, failed: 0 });
    assert_eq!(s.clear_queue().unwrap(), 1);
    assert_eq!(s.queue_counts().unwrap(), QueueCounts::default());
}

#[test]
fn requests_are_counted_by_japanese_day() {
    let db = TempDb::new("log");
    let s = db.open();
    for t in [at(25, 23, 59), at(26, 0, 0), at(26, 23, 59), at(27, 0, 0)] {
        s.log_request("session", t).unwrap();
    }
    let id = s.log_request("odds/3/2026-12-26/1", at(26, 12, 0)).unwrap();
    s.log_response(id, 200).unwrap();
    assert_eq!(s.requests_on(date(2026, 12, 26)).unwrap(), 3);
    s.prune_request_log(date(2026, 12, 27)).unwrap();
    assert_eq!(s.requests_on(date(2026, 12, 26)).unwrap(), 0);
    assert_eq!(s.requests_on(date(2026, 12, 27)).unwrap(), 1);
}

#[test]
fn the_list_of_today_is_renewed_after_midnight() {
    let db = TempDb::new("midnight");
    let mut s = db.open();
    let body = serde_json::json!({"today": []});
    s.ingest(&Resource::HoldToday, &body, at(26, 23, 58)).unwrap();
    assert!(!s.should_fetch(&Resource::HoldToday, at(26, 23, 59)).unwrap());
    assert!(s.should_fetch(&Resource::HoldToday, at(27, 0, 0)).unwrap());
}

#[test]
fn results_wait_until_the_race_is_over() {
    let db = TempDb::new("start");
    let mut s = db.open();
    let key = fixtures::key(1);
    let result = Resource::Result(key);
    assert!(s.should_fetch(&result, at(26, 9, 0)).unwrap(), "発走時刻が分からなければ取る");
    s.ingest(&Resource::Info(key), &fixtures::info(&key), at(26, 9, 0)).unwrap();
    assert!(!s.should_fetch(&result, at(26, 11, 0)).unwrap());
    assert!(s.should_fetch(&result, at(26, 11, 1)).unwrap());
}

#[test]
fn a_version_1_database_is_upgraded_in_place() {
    let db = TempDb::new("v1");
    {
        let c = Connection::open(&db.0).unwrap();
        c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute("INSERT INTO collect_tasks (resource, priority) VALUES ('today', 1)", []).unwrap();
        c.execute("INSERT INTO user_favorites VALUES ('0001', '2026-12-01T00:00:00')", []).unwrap();
    }
    let s = db.open();
    assert_eq!(s.overview().unwrap().schema_version, 4);
    assert_eq!(s.favorites().unwrap(), ["0001"]);
    let task = s.next_task(false).unwrap().unwrap();
    assert_eq!((task.job, task.force), (Job::Today, false));
}

/// 画面と収集は別の接続で同時に書く。どちらも「使用中」で失敗してはいけない
#[test]
fn two_connections_can_write_at_once() {
    let db = TempDb::new("two");
    let mut collector = db.open();
    let mut ui = db.open();
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for n in 1..=12 {
                let key = fixtures::key(n);
                collector.ingest(&Resource::Program(key), &fixtures::program(&key), at(29, 1, 0)).unwrap();
                collector.ingest(&Resource::Result(key), &fixtures::result(&key), at(29, 1, 0)).unwrap();
            }
        });
        scope.spawn(|| {
            for n in 1..=100 {
                ui.enqueue(&jobs(&["today"]), Priority::Today, false).unwrap();
                ui.set_memo(&fixtures::key(n % 12 + 1), "メモ", at(29, 1, 0)).unwrap();
            }
        });
    });
    assert_eq!(ui.overview().unwrap().raw_responses, 24);
}

#[test]
fn asking_again_forgets_the_old_failure() {
    let mut s = Store::open_in_memory().unwrap();
    let jobs: Vec<Job> =
        ["day/3/2026-12-26", "odds/3/2026-12-26/1", "odds/3/2026-12-26/2"].map(|j| j.parse().unwrap()).into();
    s.enqueue(&jobs, Priority::Past, false).unwrap();
    for id in [2, 3] {
        s.fail_task(id, "直らない失敗", true).unwrap();
    }
    let failed = |s: &Store| s.failures(10).unwrap().into_iter().map(|f| f.0).collect::<Vec<_>>();
    assert_eq!(failed(&s), ["odds/3/2026-12-26/2", "odds/3/2026-12-26/1"], "新しい順");
    // ほかの依頼が残っている間に、画面のボタンで取り直す
    s.enqueue(&jobs[1..2], Priority::Screen, true).unwrap();
    assert_eq!(failed(&s), ["odds/3/2026-12-26/2"]);
    assert_eq!(s.screen_jobs().unwrap(), ["odds/3/2026-12-26/1"]);
}
