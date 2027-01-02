//! 偽の時計と偽のサイトで、送る順番・間隔・止まり方を確かめる。

use collector::{Clock, Engine, Limits, Request, Response, Session, Step, Transport};
use jiff::civil::{Date, DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;
use store::{Job, Priority, Store};

const GAP: Duration = Duration::from_secs(2);

type Reply = Result<Response, String>;
type Special = Box<dyn FnMut(&str, usize) -> Option<Reply>>;

/// 時計とサイトの共通の状態
struct World {
    start: DateTime,
    uptime: Cell<Duration>,
    latency: Cell<Duration>,
    sent: RefCell<Vec<(Duration, String)>>,
    /// 普段と違う応答を返すときに使う。引数は宛先と、それまでに送った数
    special: RefCell<Special>,
}

#[derive(Clone)]
struct Shared(Rc<World>);

impl Clock for Shared {
    fn now(&self) -> DateTime {
        self.0.start.saturating_add(self.0.uptime.get())
    }

    fn uptime(&self) -> Duration {
        self.0.uptime.get()
    }
}

fn reply(status: u16, text: impl Into<String>) -> Reply {
    Ok(Response { status, text: text.into(), ..Response::default() })
}

fn success(body: Value) -> Reply {
    reply(200, json!({"result": "Success", "body": body}).to_string())
}

fn nothing() -> Reply {
    reply(200, r#"{"result":"Error","errors":[{"code":"4101","message":"該当なし"}]}"#)
}

fn list(days: &[&str]) -> Value {
    let days: Vec<Value> = days.iter().map(|d| json!({"raceDate": d, "finalRaceNo": 12})).collect();
    json!([{"placeCode": 3, "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26", "raceList": days}])
}

/// 2026-12-26 の伊勢崎(3)だけが開催中のサイト
fn normal(target: &str) -> Reply {
    if target == "session" {
        let set_cookies =
            vec!["XSRF-TOKEN=t%3D; path=/".to_owned(), "race_info_session=s; path=/".to_owned()];
        return Ok(Response { status: 200, set_cookies, ..Response::default() });
    }
    match target.parse::<Resource>().unwrap() {
        Resource::HoldToday => success(json!({"today": [
            {"placeCode": 3, "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26", "paragraphday": 3},
            {"placeCode": 5, "periodStartDate": "2026-12-28", "periodEndDate": "2026-12-30", "paragraphday": 0}
        ]})),
        Resource::HoldRecent(_) => success(list(&["2026-12-26", "2026-12-25", "2026-12-24"])),
        r => {
            let key = *r.race().unwrap();
            if key.place != 3 {
                return nothing();
            }
            success(match r {
                Resource::Info(_) => fixtures::info(&key),
                Resource::Program(_) => fixtures::program(&key),
                Resource::Result(_) => fixtures::result(&key),
                _ => fixtures::odds(),
            })
        }
    }
}

fn target_of(request: &Request) -> String {
    let body = request.body.as_ref();
    let race = |kind: &str| {
        let b = body.unwrap();
        format!("{kind}/{}/{}/{}", b["placeCode"], b["raceDate"].as_str().unwrap(), b["raceNo"])
    };
    match request.path {
        "/race_info/" => "session".to_owned(),
        "/race_info/OtherRaceInfo" => race("info"),
        "/race_info/Program" => race("program"),
        "/race_info/RaceResult" => race("result"),
        "/race_info/Odds" => race("odds"),
        "/race_info/XML/Hold/Today" => "hold/today".to_owned(),
        "/race_info/XML/Hold/Recent" => format!("hold/recent/{}", body.unwrap()["placeCode"]),
        other => panic!("知らない宛先 {other}"),
    }
}

impl Transport for Shared {
    fn send(&mut self, request: &Request, session: Option<&Session>) -> Reply {
        let w = &self.0;
        let target = target_of(request);
        assert_eq!(session.is_none(), target == "session", "{target}");
        if let Some(s) = session {
            assert_eq!((s.cookie.as_str(), s.xsrf.as_str()), ("XSRF-TOKEN=t%3D; race_info_session=s", "t="));
        }
        let nth = w.sent.borrow().len();
        w.sent.borrow_mut().push((w.uptime.get(), target.clone()));
        w.uptime.set(w.uptime.get() + w.latency.get());
        let special = (w.special.borrow_mut())(&target, nth);
        special.unwrap_or_else(|| normal(&target))
    }
}

struct Site {
    world: Shared,
    db: PathBuf,
}

impl Site {
    fn at(name: &str, start: DateTime) -> Self {
        let db = std::env::temp_dir().join(format!("autorace-c-{}-{name}.db", std::process::id()));
        let site = Self {
            world: Shared(Rc::new(World {
                start,
                uptime: Cell::new(Duration::ZERO),
                latency: Cell::new(Duration::from_millis(100)),
                sent: RefCell::default(),
                special: RefCell::new(Box::new(|_, _| None)),
            })),
            db,
        };
        site.remove();
        site
    }

    /// 開催日の3日後
    fn later(name: &str) -> Self {
        Self::at(name, date(2026, 12, 29).at(12, 0, 0, 0))
    }

    /// アプリを開き直すのと同じ
    fn open(&self) -> Engine<Shared, Shared> {
        self.open_with(Limits::default())
    }

    fn open_with(&self, limits: Limits) -> Engine<Shared, Shared> {
        Engine::new(Store::open(&self.db).unwrap(), self.world.clone(), self.world.clone(), limits).unwrap()
    }

    fn special(&self, f: impl FnMut(&str, usize) -> Option<Reply> + 'static) {
        *self.world.0.special.borrow_mut() = Box::new(f);
    }

    fn pass(&self, d: Duration) {
        self.world.0.uptime.set(self.world.0.uptime.get() + d);
    }

    fn sent(&self) -> Vec<String> {
        self.world.0.sent.borrow().iter().map(|(_, t)| t.clone()).collect()
    }

    fn gaps(&self) -> Vec<Duration> {
        self.world.0.sent.borrow().windows(2).map(|w| w[1].0 - w[0].0).collect()
    }

    /// 送るものがなくなるか、止まるまで進める
    fn run(&self, engine: &mut Engine<Shared, Shared>) -> Step {
        self.run_until(engine, usize::MAX)
    }

    fn run_until(&self, engine: &mut Engine<Shared, Shared>, sends: usize) -> Step {
        for _ in 0..20_000 {
            if self.world.0.sent.borrow().len() >= sends {
                return Step::Progress;
            }
            match engine.step().unwrap() {
                Step::Progress => {}
                Step::Wait(d) => self.pass(d),
                end => return end,
            }
        }
        panic!("終わらない");
    }

    fn remove(&self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.db.display()));
        }
    }
}

impl Drop for Site {
    fn drop(&mut self) {
        self.remove();
    }
}

fn day(place: u8, d: i8) -> Job {
    Job::Day { place, date: date(2026, 12, d) }
}

fn job(s: &str) -> Job {
    s.parse().unwrap()
}

fn halted(step: Step, word: &str) {
    match step {
        Step::Halted(reason) => assert!(reason.contains(word), "{reason}"),
        other => panic!("止まっていない: {other:?}"),
    }
}

#[test]
fn a_day_is_collected_once_with_gaps() {
    let site = Site::later("day");
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);

    let sent = site.sent();
    assert_eq!(sent.len(), 1 + 48);
    assert_eq!(sent[..3], ["session", "info/3/2026-12-26/1", "program/3/2026-12-26/1"]);
    assert!(site.gaps().iter().all(|g| *g >= GAP), "{:?}", site.gaps());
    assert!(site.world.0.sent.borrow()[0].0 >= GAP, "開いた直後に送っている");
    assert_eq!(e.store().overview().unwrap().races, 12);

    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);
    assert_eq!(site.sent().len(), 49, "保存済みの日を取り直している");
}

#[test]
fn a_day_without_races_costs_one_request() {
    let site = Site::later("none");
    let mut e = site.open();
    e.store().enqueue(&[day(2, 26)], Priority::Past, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);
    assert_eq!(site.sent(), ["session", "info/2/2026-12-26/1"]);
    assert_eq!(e.store().queue_counts().unwrap().failed, 0);
}

#[test]
fn what_a_range_sends_is_known_beforehand() {
    let site = Site::later("plan");
    let mut e = site.open();
    let range: Vec<(u8, Date)> =
        (24..=26).flat_map(|d| (2..=6).map(move |place| (place, date(2026, 12, d)))).collect();
    let plan = |e: &mut Engine<Shared, Shared>| {
        let p = e.store().collect_plan(&range, site.world.now()).unwrap();
        (p.days, p.requests, p.unknown)
    };
    assert_eq!(plan(&mut e), (0, 0, 15), "何も知らなければ、1日1件");
    let held = list(&["2026-12-26", "2026-12-25", "2026-12-24"]);
    e.store().ingest(&Resource::HoldRecent(3), &held, site.world.now()).unwrap();
    assert_eq!(plan(&mut e), (3, 3 * 48, 12));
    e.store().enqueue(&[day(3, 25)], Priority::Past, false).unwrap();
    site.run_until(&mut e, 11);
    assert_eq!(plan(&mut e), (3, 3 * 48 - 10, 12), "途中まで集めた日は、残りだけ");

    // 集めてみると、数えたとおりの件数を送る
    let jobs: Vec<Job> = range.iter().map(|(place, date)| Job::Day { place: *place, date: *date }).collect();
    e.store().enqueue(&jobs, Priority::Past, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);
    assert_eq!(site.sent().len(), 11 + 3 * 48 - 10 + 12);
    assert_eq!(plan(&mut e), (0, 0, 0), "集め終えた日と、開催のなかった日");
}

#[test]
fn the_screen_goes_first() {
    let site = Site::later("screen");
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    site.run_until(&mut e, 5);
    e.store().enqueue(&[job("odds/3/2026-12-25/9")], Priority::Screen, false).unwrap();
    site.run_until(&mut e, 6);
    assert_eq!(site.sent()[5], "odds/3/2026-12-25/9");
    assert_eq!(site.run(&mut e), Step::Idle);
    assert!(site.gaps().iter().all(|g| *g >= GAP));

    // 一時停止中も、画面からの依頼だけは送る
    e.paused = true;
    e.store().enqueue(&[day(3, 25)], Priority::Past, false).unwrap();
    e.store().enqueue(&[job("info/3/2026-12-24/5")], Priority::Screen, false).unwrap();
    let before = site.sent().len();
    assert_eq!(site.run(&mut e), Step::Idle);
    assert_eq!(site.sent()[before..], ["info/3/2026-12-24/5"]);
}

#[test]
fn refusal_stops_everything_until_a_person_resumes() {
    for (status, reopen) in [(403, false), (429, false), (403, true), (429, true)] {
        let site = Site::later(&format!("refused{status}{reopen}"));
        site.special(move |_, nth| {
            (nth == 4).then(|| {
                let retry_after = (status == 429).then_some(Duration::from_secs(300));
                Ok(Response { status, retry_after, ..Response::default() })
            })
        });
        let mut e = site.open();
        e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
        halted(site.run(&mut e), &status.to_string());
        let refused = site.sent()[4].clone();

        // 時間がたっても、画面からの依頼でも、開き直しても送らない
        site.pass(Duration::from_secs(5));
        e.store().enqueue(&[job("info/3/2026-12-24/5")], Priority::Screen, false).unwrap();
        halted(site.run(&mut e), &status.to_string());
        halted(site.run(&mut site.open()), &status.to_string());
        assert_eq!(site.sent().len(), 5);

        // 再開しても、開き直してから再開しても、求められた時間(なければ60秒)は待つ
        if reopen {
            e = site.open();
        }
        e.resume().unwrap();
        assert_eq!(site.run(&mut e), Step::Idle);
        let wait = if status == 429 { 300 } else { 60 };
        assert!(site.gaps()[4] >= Duration::from_secs(wait), "{:?}", site.gaps()[4]);
        assert!(site.sent()[5..].contains(&refused), "断られた分を取り直していない");
        assert_eq!(e.store().halt_reason().unwrap(), None);
    }
}

#[test]
fn three_failures_in_a_row_stop() {
    for broken in [reply(503, ""), Err("接続できない".to_owned())] {
        let site = Site::later("errors");
        let answer = broken.clone();
        site.special(move |_, nth| (nth >= 3).then(|| answer.clone()));
        let mut e = site.open();
        e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
        halted(site.run(&mut e), "3回続いた");
        assert_eq!(site.sent().len(), 6);
        // 失敗するたびに間を広げる
        assert!(site.gaps()[3] >= Duration::from_secs(10) && site.gaps()[4] >= Duration::from_secs(30));

        // 直ってから再開すれば、残りが取れる
        site.special(|_, _| None);
        e.resume().unwrap();
        assert_eq!(site.run(&mut e), Step::Idle);
        assert_eq!(e.store().queue_counts().unwrap().failed, 0);
        assert_eq!(e.store().overview().unwrap().raw_responses, 48);
    }
}

#[test]
fn one_broken_race_does_not_block_the_rest() {
    let site = Site::later("broken");
    site.special(|t, _| (t == "odds/3/2026-12-26/2").then(|| reply(500, "")));
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    // 最後にこの1件だけが残り、続けて失敗する。3回であきらめる
    let end = site.run(&mut e);
    assert_eq!(site.sent().iter().filter(|t| *t == "odds/3/2026-12-26/2").count(), 3);
    assert_eq!(end, Step::Idle);
    let failures = e.store().failures(10).unwrap();
    assert_eq!(failures.len(), 1);
    assert!(failures[0].1.contains("500"));
    assert_eq!(e.store().overview().unwrap().raw_responses, 47);
}

#[test]
fn the_daily_limit_survives_a_restart() {
    let site = Site::later("limit");
    let limits = Limits { per_day: 10, ..Limits::default() };
    let mut e = site.open_with(limits.clone());
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    halted(site.run(&mut e), "上限");
    assert_eq!(site.sent().len(), 10);

    let mut e = site.open_with(limits);
    e.resume().unwrap();
    halted(site.run(&mut e), "上限");
    assert_eq!(site.sent().len(), 10, "開き直すと数え直している");

    site.pass(Duration::from_secs(12 * 3600));
    e.resume().unwrap();
    halted(site.run(&mut e), "上限");
    assert_eq!(site.sent().len(), 20);
}

#[test]
fn an_expired_session_is_renewed() {
    for expired in [reply(419, ""), reply(302, ""), reply(200, "<html></html>")] {
        let site = Site::later("expired");
        let answer = expired.clone();
        site.special(move |_, nth| (nth == 10).then(|| answer.clone()));
        let mut e = site.open();
        e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
        assert_eq!(site.run(&mut e), Step::Idle);
        let sent = site.sent();
        assert_eq!(sent.len(), 1 + 48 + 2);
        assert_eq!(sent[11], "session");
        assert_eq!(sent[12], sent[10]);
        assert_eq!(e.store().queue_counts().unwrap().failed, 0);
    }
}

#[test]
fn a_maintenance_page_does_not_cause_a_loop() {
    let site = Site::later("maintenance");
    site.special(|t, _| (t != "session").then(|| reply(200, "<html>メンテナンス中</html>")));
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    halted(site.run(&mut e), "画面");
    assert_eq!(site.sent().len(), 6);

    let site = Site::later("no-session");
    site.special(|_, _| Some(reply(200, "<html></html>")));
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    halted(site.run(&mut e), "接続できません");
    assert_eq!(site.sent().len(), 3);
}

#[test]
fn collection_continues_after_a_restart() {
    let site = Site::later("restart");
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    site.run_until(&mut e, 20);
    drop(e);

    let mut e = site.open();
    assert_eq!(site.run(&mut e), Step::Idle);
    let mut data: Vec<String> = site.sent().into_iter().filter(|t| t != "session").collect();
    assert_eq!(data.len(), 48);
    data.sort();
    data.dedup();
    assert_eq!(data.len(), 48, "同じものを2回取っている");
    assert!(site.gaps().iter().all(|g| *g >= GAP));
}

#[test]
fn today_skips_races_that_have_not_finished() {
    // 発走は 10:56。その前は結果を取りに行かない
    let site = Site::at("today", date(2026, 12, 26).at(9, 0, 0, 0));
    let mut e = site.open();
    e.store().enqueue(&[Job::Today], Priority::Today, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);
    let sent = site.sent();
    assert_eq!(sent[1], "hold/today");
    assert_eq!(sent.len(), 1 + 1 + 36);
    assert!(!sent.iter().any(|t| t.starts_with("result") || t.contains("/5/")));

    // 発走の後にもう一度押すと結果も取れ、さらにもう一度押しても結果は取り直さない
    site.pass(Duration::from_secs(3 * 3600));
    for results in [12, 12] {
        e.store().enqueue(&[Job::Today], Priority::Today, false).unwrap();
        assert_eq!(site.run(&mut e), Step::Idle);
        assert_eq!(site.sent().iter().filter(|t| t.starts_with("result")).count(), results);
        site.pass(Duration::from_secs(3600));
    }
}

#[test]
fn recent_days_are_taken_from_the_oldest() {
    let site = Site::at("recent", date(2026, 12, 26).at(20, 0, 0, 0));
    let mut e = site.open();
    e.store().enqueue(&[Job::Recent(3)], Priority::Past, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);
    let sent = site.sent();
    assert_eq!(sent[1..4], ["hold/recent/3", "info/3/2026-12-24/1", "info/3/2026-12-25/1"]);
    assert_eq!(sent.len(), 2 + 96);
    assert!(!sent.iter().any(|t| t.contains("2026-12-26")), "本日の分は含めない");
}

#[test]
fn a_changed_format_stops_but_keeps_the_original() {
    let site = Site::later("format");
    site.special(|t, _| t.starts_with("program").then(|| success(json!({"renamed": []}))));
    let mut e = site.open();
    let jobs =
        [1, 2, 3, 4].map(|n| Job::Fetch(Resource::Program(RaceKey::new(3, date(2026, 12, 26), n).unwrap())));
    e.store().enqueue(&jobs, Priority::Past, false).unwrap();
    halted(site.run(&mut e), "応答を読めません");
    assert_eq!(site.sent().len(), 4);
    assert_eq!(e.store().overview().unwrap().raw_responses, 3);
    assert_eq!(e.store().queue_counts().unwrap().failed, 3);
}

/// つながるまでの時間は毎回違う。届く間隔が2秒を割らないように、応答が返ってから数える
#[test]
fn the_interval_starts_when_the_answer_arrives() {
    let site = Site::later("arrival");
    let latency = Duration::from_millis(700);
    site.world.0.latency.set(latency);
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    site.run_until(&mut e, 5);
    assert!(site.gaps().iter().all(|g| *g >= GAP + latency), "{:?}", site.gaps());
}

#[test]
fn a_slow_site_gets_more_rest() {
    let site = Site::later("slow");
    site.world.0.latency.set(Duration::from_secs(8));
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    site.run_until(&mut e, 5);
    assert!(site.gaps().iter().all(|g| *g >= Duration::from_secs(16)), "{:?}", site.gaps());
}

/// 送信中に PC がスリープすると、起きたときに時間切れになる
#[test]
fn a_sleeping_pc_is_not_a_slow_site() {
    let site = Site::later("sleep");
    let world = site.world.clone();
    let slept = Duration::from_secs(65 * 60);
    site.special(move |_, nth| {
        (nth == 5).then(|| {
            world.0.uptime.set(world.0.uptime.get() + slept);
            Err("timeout: global".to_owned())
        })
    });
    let mut e = site.open();
    e.store().enqueue(&[day(3, 26)], Priority::Past, false).unwrap();
    assert_eq!(site.run(&mut e), Step::Idle);
    let rest = site.gaps()[5] - slept;
    assert!(rest >= GAP && rest <= Duration::from_secs(30), "{rest:?}");
    // 送り直しの1件が増えるだけで、取りこぼさない
    assert_eq!(site.sent().len(), 50);
    assert_eq!(e.store().queue_counts().unwrap().failed, 0);
}

#[test]
fn a_person_can_fetch_again() {
    let site = Site::later("force");
    let mut e = site.open();
    let odds = [job("odds/3/2026-12-26/1")];
    for (force, total) in [(false, 1), (false, 1), (true, 2), (false, 2)] {
        e.store().enqueue(&odds, Priority::Screen, force).unwrap();
        assert_eq!(site.run(&mut e), Step::Idle);
        assert_eq!(site.sent().len(), 1 + total);
    }
}
