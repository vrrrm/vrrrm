//! 何を、いつ送るかの判断。`step` を1回呼ぶと、送信は多くても1件。

use crate::endpoint::{Answer, SESSION, read_answer, request_for};
use crate::transport::TIMEOUT;
use crate::{Request, Response, Session, Transport};
use jiff::civil::{Date, DateTime};
use parse::{Parsed, RaceKey, Resource};
use std::time::{Duration, Instant};
use store::{Job, Store, StoreError, Task};

/// 失敗したときに、同じ依頼を何回まで試すか
const MAX_ATTEMPTS: i64 = 3;
/// 断られたときに `Retry-After` がなければ、再開しても開き直しても、この時間は送らない
const REFUSED_HOLD: Duration = Duration::from_secs(60);
const MAX_HOLD: Duration = Duration::from_secs(3600);
/// 最終レースの番号が分からないとき
const USUAL_RACES: i64 = 12;

#[derive(Debug, Clone)]
pub struct Limits {
    /// 応答が返ってから次の送信まで
    pub interval: Duration,
    /// 日本時間の1日に送る数
    pub per_day: i64,
    /// 失敗が何回続いたら止まるか
    pub max_errors: usize,
    /// 1回目、2回目の失敗の後に待つ時間
    pub backoff: [Duration; 2],
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            interval: Duration::from_secs(2),
            per_day: 2000,
            max_errors: 3,
            backoff: [Duration::from_secs(10), Duration::from_secs(30)],
        }
    }
}

pub trait Clock {
    /// 日本時間
    fn now(&self) -> DateTime;
    /// 戻らない時計。PC の時刻合わせで間隔が狂わないように、間隔はこちらで測る
    fn uptime(&self) -> Duration;
}

pub struct SystemClock(Instant);

impl Default for SystemClock {
    fn default() -> Self {
        Self(Instant::now())
    }
}

impl Clock for SystemClock {
    fn now(&self) -> DateTime {
        store::jst_now()
    }

    fn uptime(&self) -> Duration {
        self.0.elapsed()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// 依頼がない
    Idle,
    /// 次に送れるまでの時間
    Wait(Duration),
    /// 1つ進んだ
    Progress,
    /// 止まっている。人が再開するまで何も送らない
    Halted(String),
}

enum Plan {
    Done,
    Expand(Vec<Job>),
    Send(Resource),
}

pub struct Engine<T, C> {
    store: Store,
    transport: T,
    clock: C,
    limits: Limits,
    session: Option<Session>,
    /// 今のセッションで、一度でも正しい応答を得たか
    session_works: bool,
    next_send: Duration,
    errors: usize,
    halted: Option<String>,
    /// 真なら、画面からの依頼だけを処理する
    pub paused: bool,
}

impl<T: Transport, C: Clock> Engine<T, C> {
    pub fn new(store: Store, transport: T, clock: C, limits: Limits) -> Result<Self, StoreError> {
        let halted = store.halt_reason()?;
        store.prune_request_log(clock.now().date().saturating_sub(jiff::Span::new().days(90)))?;
        // 開き直した直後に送ると、前回の最後の送信と近くなりうる
        let next_send = clock.uptime() + limits.interval;
        let hold = store.hold_until()?.map(|until| clock.now().duration_until(until));
        let mut engine = Self {
            store,
            transport,
            clock,
            limits,
            session: None,
            session_works: false,
            next_send,
            errors: 0,
            halted,
            paused: false,
        };
        if let Some(wait) = hold.and_then(|d| Duration::try_from(d).ok()) {
            engine.hold(wait);
        }
        Ok(engine)
    }

    pub fn store(&mut self) -> &mut Store {
        &mut self.store
    }

    pub fn resume(&mut self) -> Result<(), StoreError> {
        self.halted = None;
        self.errors = 0;
        self.store.set_halt_reason(None)
    }

    pub fn halt(&mut self, reason: String) -> Step {
        // 保存に失敗しても、この起動の間は止まったままにする
        let _ = self.store.set_halt_reason(Some(&reason));
        self.halted = Some(reason.clone());
        Step::Halted(reason)
    }

    pub fn step(&mut self) -> Result<Step, StoreError> {
        if let Some(reason) = &self.halted {
            return Ok(Step::Halted(reason.clone()));
        }
        let Some(task) = self.store.next_task(self.paused)? else { return Ok(Step::Idle) };
        let now = self.clock.now();
        let resource = match self.plan(&task, now)? {
            Plan::Done => {
                self.store.finish_task(task.id)?;
                return Ok(Step::Progress);
            }
            Plan::Expand(jobs) => {
                self.store.expand_task(task.id, &jobs)?;
                return Ok(Step::Progress);
            }
            Plan::Send(resource) => resource,
        };

        if self.store.requests_on(now.date())? >= self.limits.per_day {
            let reason = format!(
                "1日の上限({}件)に達しました。日付が変わってから再開してください",
                self.limits.per_day
            );
            return Ok(self.halt(reason));
        }
        let uptime = self.clock.uptime();
        if uptime < self.next_send {
            return Ok(Step::Wait(self.next_send - uptime));
        }
        if self.session.is_none() { self.open_session(&task) } else { self.fetch(&task, &resource, now) }
    }

    fn plan(&self, task: &Task, now: DateTime) -> Result<Plan, StoreError> {
        let today = now.date();
        Ok(match &task.job {
            Job::Fetch(r) if task.force || self.store.should_fetch(r, now)? => Plan::Send(r.clone()),
            Job::Fetch(_) => Plan::Done,
            Job::Day { date, .. } if *date > today => Plan::Done,
            Job::Day { place, date } => self.plan_day(*place, *date, now)?,
            Job::Today => self.plan_list(Resource::HoldToday, now, |date| date == today)?,
            Job::Recent(place) => self.plan_list(Resource::HoldRecent(*place), now, |date| date < today)?,
        })
    }

    /// 開催の一覧を取り、当てはまる日を1日分ずつの依頼にする
    fn plan_list(
        &self,
        list: Resource,
        now: DateTime,
        wanted: impl Fn(Date) -> bool,
    ) -> Result<Plan, StoreError> {
        if self.store.should_fetch(&list, now)? {
            return Ok(Plan::Send(list));
        }
        let Some(body) = self.store.latest_raw(&list)? else { return Ok(Plan::Done) };
        let Parsed::Schedule(meetings) = parse::parse(&list, &body)? else { return Ok(Plan::Done) };
        let mut days: Vec<(Date, u8)> = Vec::new();
        for m in meetings {
            let Ok(place) = u8::try_from(m.meeting.place_code) else { continue };
            days.extend(m.days.iter().filter(|d| wanted(d.date)).map(|d| (d.date, place)));
        }
        // オッズがいつまで残るか分からないので、古い日から取る
        days.sort_unstable();
        days.dedup();
        Ok(Plan::Expand(days.into_iter().map(|(date, place)| Job::Day { place, date }).collect()))
    }

    /// まず 1R の情報だけを取る。開催がなければ、その1件で終わる
    fn plan_day(&self, place: u8, date: Date, now: DateTime) -> Result<Plan, StoreError> {
        let first = Resource::Info(RaceKey::new(place.into(), date, 1)?);
        if self.store.should_fetch(&first, now)? {
            return Ok(Plan::Send(first));
        }
        if self.store.is_empty(&first)? {
            return Ok(Plan::Done);
        }
        let last = self.store.final_race_no(place, date)?.unwrap_or(USUAL_RACES);
        let mut jobs = Vec::new();
        for race_no in 1..=last {
            let key = RaceKey::new(place.into(), date, race_no)?;
            for r in [Resource::Info(key), Resource::Program(key), Resource::Result(key), Resource::Odds(key)]
            {
                if self.store.should_fetch(&r, now)? {
                    jobs.push(Job::Fetch(r));
                }
            }
        }
        Ok(Plan::Expand(jobs))
    }

    fn send(&mut self, target: &str, request: &Request) -> Result<Result<Response, String>, StoreError> {
        let log = self.store.log_request(target, self.clock.now())?;
        let sent = self.clock.uptime();
        self.hold(self.limits.interval);
        let result = self.transport.send(request, self.session.as_ref());
        if let Ok(r) = &result {
            self.store.log_response(log, r.status)?;
        }
        // 送り始めから数えると、つながるまでの時間の差で、サイトに届く間隔が縮む。返ってから数える。
        // サイトが重いときは、応答にかかった時間と同じだけ休む。
        // TIMEOUT より長いのは PC がスリープしていたときなので、その分は数えない
        self.hold((self.clock.uptime() - sent).min(TIMEOUT).max(self.limits.interval));
        Ok(result)
    }

    /// 今から少なくとも `wait` の間は送らない
    fn hold(&mut self, wait: Duration) {
        self.next_send = self.next_send.max(self.clock.uptime() + wait.min(MAX_HOLD));
    }

    fn open_session(&mut self, task: &Task) -> Result<Step, StoreError> {
        let result = self.send("session", &SESSION)?;
        let response = match self.check(task, result)? {
            Ok(r) => r,
            Err(step) => return Ok(step),
        };
        match Session::from_cookies(&response.set_cookies) {
            Some(s) if response.status == 200 => {
                self.session = Some(s);
                self.session_works = false;
                Ok(Step::Progress)
            }
            _ => self.failed(task, format!("サイトに接続できません(HTTP {})", response.status), false),
        }
    }

    fn fetch(&mut self, task: &Task, resource: &Resource, now: DateTime) -> Result<Step, StoreError> {
        let result = self.send(&resource.to_string(), &request_for(resource))?;
        let response = match self.check(task, result)? {
            Ok(r) => r,
            Err(step) => return Ok(step),
        };
        let answer = match response.status {
            200 => read_answer(&response.text),
            300..=399 | 419 => Answer::Page,
            status => return self.rejected(task, format!("サイトが HTTP {status} を返しました")),
        };
        match answer {
            Answer::Page => {
                self.session = None;
                if self.session_works {
                    // セッション切れ。作り直してからもう一度取る
                    return Ok(Step::Progress);
                }
                return self.failed(task, "データの代わりに画面が返りました".to_owned(), false);
            }
            Answer::Refused(message) => {
                self.session_works = true;
                return self.rejected(task, format!("サイトがエラーを返しました({message})"));
            }
            Answer::Empty => self.store.mark_empty(resource, now)?,
            Answer::Body(body) => match self.store.ingest(resource, &body, now) {
                Ok(_) => {}
                // 原本は保存済み。パーサーを直せば取り直さずに済む
                Err(StoreError::Parse(e)) => {
                    self.session_works = true;
                    return self.rejected(task, format!("応答を読めません({e})"));
                }
                Err(e) => return Err(e),
            },
        }
        self.session_works = true;
        self.errors = 0;
        if matches!(task.job, Job::Fetch(_)) {
            self.store.finish_task(task.id)?;
        }
        Ok(Step::Progress)
    }

    /// どの送信にも共通の失敗を片付ける。続けてよければ応答を返す
    fn check(
        &mut self,
        task: &Task,
        result: Result<Response, String>,
    ) -> Result<Result<Response, Step>, StoreError> {
        Ok(match result {
            Err(e) => Err(self.failed(task, format!("通信できませんでした({e})"), false)?),
            Ok(r) if matches!(r.status, 403 | 429) => {
                let wait = r.retry_after.unwrap_or(REFUSED_HOLD).min(MAX_HOLD);
                self.hold(wait);
                // 秒より細かい端数は保存されないので、1秒足しておく
                self.store.set_hold_until(self.clock.now().saturating_add(wait + Duration::from_secs(1)))?;
                Err(self.halt(format!(
                    "サイトに断られました(HTTP {})。時間をおいてから再開してください",
                    r.status
                )))
            }
            Ok(r) if r.status >= 500 => {
                Err(self.failed(task, format!("サイトが HTTP {} を返しました", r.status), true)?)
            }
            Ok(r) => Ok(r),
        })
    }

    /// 時間をおけば直るかもしれない失敗。`counts` が真なら、3回であきらめる
    fn failed(&mut self, task: &Task, message: String, counts: bool) -> Result<Step, StoreError> {
        self.store.fail_task(task.id, &message, counts && task.attempts + 1 >= MAX_ATTEMPTS)?;
        self.after_error(message, true)
    }

    /// 繰り返しても同じ結果になる失敗
    fn rejected(&mut self, task: &Task, message: String) -> Result<Step, StoreError> {
        self.store.fail_task(task.id, &message, true)?;
        self.after_error(message, false)
    }

    fn after_error(&mut self, message: String, backoff: bool) -> Result<Step, StoreError> {
        self.errors += 1;
        if self.errors >= self.limits.max_errors {
            return Ok(
                self.halt(format!("失敗が{}回続いたので止めました。最後の失敗: {message}", self.errors))
            );
        }
        if backoff {
            self.hold(self.limits.backoff[(self.errors - 1).min(1)]);
        }
        Ok(Step::Progress)
    }
}
