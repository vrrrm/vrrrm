//! 本物の時計と別スレッドで、始め方・止め方・占有を確かめる。

use collector::{
    Clock, Collector, Limits, Request, Response, RunState, Session, StartError, SystemClock, Transport,
};
use jiff::civil::DateTime;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use store::{Job, Priority, Store};

#[derive(Clone, Default)]
struct Site(Arc<Mutex<Vec<Instant>>>);

impl Site {
    fn count(&self) -> usize {
        self.0.lock().unwrap().len()
    }
}

impl Transport for Site {
    fn send(&mut self, request: &Request, _: Option<&Session>) -> Result<Response, String> {
        self.0.lock().unwrap().push(Instant::now());
        let set_cookies = vec!["XSRF-TOKEN=t".to_owned()];
        let text = match request.path {
            "/race_info/" => "",
            _ => r#"{"result":"Error","errors":[{"code":"4101"}]}"#,
        };
        Ok(Response { status: 200, set_cookies, text: text.to_owned(), ..Response::default() })
    }
}

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("autorace-w-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn store(&self) -> Store {
        Store::open(&self.0.join("a.db")).unwrap()
    }

    fn start(&self, site: &Site) -> Result<Collector, StartError> {
        let limits = Limits { interval: Duration::from_millis(40), ..Limits::default() };
        Collector::start(self.store(), site.clone(), SystemClock::default(), limits, &self.0.join("a.lock"))
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn jobs(from: i8, n: i8) -> Vec<Job> {
    (from..from + n).map(|d| format!("info/3/2026-11-{d:02}/1").parse().unwrap()).collect()
}

fn wait_for(what: &str, ok: impl Fn() -> bool) {
    let started = Instant::now();
    while !ok() {
        assert!(started.elapsed() < Duration::from_secs(10), "{what} を待ちきれない");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn leftovers_wait_for_a_person() {
    let dir = Dir::new("left");
    let site = Site::default();
    let mut ui = dir.store();
    ui.enqueue(&jobs(1, 5), Priority::Past, false).unwrap();

    let c = dir.start(&site).unwrap();
    assert_eq!(c.state(), RunState::Paused);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(site.count(), 0, "勝手に始めている");

    // 画面からの依頼だけは、残りを動かさずに送る
    ui.enqueue(&jobs(20, 1), Priority::Screen, false).unwrap();
    c.wake();
    wait_for("画面の依頼", || site.count() == 2);
    std::thread::sleep(Duration::from_millis(150));
    assert_eq!(site.count(), 2);
    assert_eq!(c.state(), RunState::Paused);

    c.run_queue();
    wait_for("残りの依頼", || c.state() == RunState::Idle);
    assert_eq!(site.count(), 7);
    let times = site.0.lock().unwrap().clone();
    assert!(times.windows(2).all(|w| w[1] - w[0] >= Duration::from_millis(39)));
    c.stop();
}

#[test]
fn pause_takes_effect_at_once() {
    let dir = Dir::new("pause");
    let site = Site::default();
    let mut ui = dir.store();
    let c = dir.start(&site).unwrap();
    ui.enqueue(&jobs(1, 28), Priority::Past, false).unwrap();
    c.run_queue();
    wait_for("開始", || site.count() >= 3);
    c.pause();
    wait_for("一時停止", || c.state() == RunState::Paused);
    let stopped = site.count();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(site.count(), stopped);
    assert!(ui.queue_counts().unwrap().queued > 0);
    c.stop();
}

#[test]
fn only_one_app_collects() {
    let dir = Dir::new("lock");
    let site = Site::default();
    let first = dir.start(&site).unwrap();
    assert!(matches!(dir.start(&site), Err(StartError::AlreadyRunning)));
    first.stop();
    dir.start(&site).unwrap().stop();
}

#[test]
fn a_storage_failure_stops_instead_of_repeating() {
    let dir = Dir::new("storage");
    let site = Site::default();
    let mut ui = dir.store();
    let c = dir.start(&site).unwrap();
    rusqlite::Connection::open(dir.0.join("a.db")).unwrap().execute("DROP TABLE resource_state", []).unwrap();
    ui.enqueue(&[Job::Fetch("info/3/2026-11-01/1".parse().unwrap())], Priority::Past, true).unwrap();
    c.run_queue();
    wait_for("停止", || c.state() == RunState::Halted);
    let sent = site.count();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(site.count(), sent);
    assert!(ui.halt_reason().unwrap().unwrap().contains("データベース"));
    c.stop();
}

/// 起きたら進んでいる時計。待っている間に PC がスリープしたときの代わり
#[derive(Clone)]
struct Sleepy(Instant, Arc<Mutex<Duration>>);

impl Clock for Sleepy {
    fn now(&self) -> DateTime {
        store::jst_now()
    }

    fn uptime(&self) -> Duration {
        self.0.elapsed() + *self.1.lock().unwrap()
    }
}

#[test]
fn a_long_wait_ends_soon_after_waking_up() {
    let dir = Dir::new("sleepy");
    let site = Site::default();
    let clock = Sleepy(Instant::now(), Arc::default());
    let mut ui = dir.store();
    ui.enqueue(&jobs(1, 1), Priority::Past, false).unwrap();
    let limits = Limits { interval: Duration::from_secs(1800), ..Limits::default() };
    let c =
        Collector::start(dir.store(), site.clone(), clock.clone(), limits, &dir.0.join("a.lock")).unwrap();
    c.run_queue();
    wait_for("待ち始め", || c.waiting().is_some_and(|d| d > Duration::from_secs(1700)));
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(site.count(), 0);
    *clock.1.lock().unwrap() = Duration::from_secs(1800);
    wait_for("起きた後の送信", || site.count() == 1);
    c.stop();
}
