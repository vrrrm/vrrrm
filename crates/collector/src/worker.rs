//! 収集を1本の別スレッドで動かす。

use crate::{Clock, Engine, Limits, Step, Transport};
use std::fs::{File, TryLockError};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use store::{Store, StoreError};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunState {
    Idle,
    Running,
    /// 残りの依頼を止めている。画面からの依頼だけは送る
    Paused,
    /// 断られたか、失敗が続いた。何も送らない
    Halted,
}

#[derive(Debug, thiserror::Error)]
pub enum StartError {
    #[error("別に開いているアプリが収集を担当しています。収集は、先に開いたほうで行ってください")]
    AlreadyRunning,
    #[error("収集を始められません: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// 長く待つ間に PC がスリープすると残り時間が変わるので、この間隔で計算し直す
const RECHECK: Duration = Duration::from_secs(1);

struct Control {
    state: RunState,
    /// 次に送れる時刻
    until: Option<Instant>,
    paused: bool,
    resume: bool,
    stop: bool,
    /// 待つのをやめて、列を見直す
    poke: bool,
}

struct Shared {
    control: Mutex<Control>,
    wake: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Control> {
        self.control.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, f: impl FnOnce(&mut Control)) {
        let mut control = self.lock();
        f(&mut control);
        control.poke = true;
        self.wake.notify_all();
    }
}

pub struct Collector {
    shared: Arc<Shared>,
    thread: JoinHandle<()>,
    /// 2つのアプリが同時に送ると間隔を守れないので、開いている間は占有する
    _lock: File,
}

impl Collector {
    /// 前回の依頼が残っていても、人が再開するまで始めない
    pub fn start<T, C>(
        store: Store,
        transport: T,
        clock: C,
        limits: Limits,
        lock_path: &Path,
    ) -> Result<Self, StartError>
    where
        T: Transport + Send + 'static,
        C: Clock + Send + 'static,
    {
        let lock = File::create(lock_path)?;
        lock.try_lock().map_err(|e| match e {
            TryLockError::WouldBlock => StartError::AlreadyRunning,
            TryLockError::Error(e) => StartError::Io(e),
        })?;
        let paused = store.queue_counts()?.queued > 0;
        let engine = Engine::new(store, transport, clock, limits)?;
        let state = if paused { RunState::Paused } else { RunState::Idle };
        let control = Control { state, until: None, paused, resume: false, stop: false, poke: false };
        let shared = Arc::new(Shared { control: Mutex::new(control), wake: Condvar::new() });
        let thread = std::thread::Builder::new().name("collector".to_owned()).spawn({
            let shared = Arc::clone(&shared);
            move || run(engine, &shared)
        })?;
        Ok(Self { shared, thread, _lock: lock })
    }

    pub fn state(&self) -> RunState {
        self.shared.lock().state
    }

    /// 次に送れるまでの時間
    pub fn waiting(&self) -> Option<Duration> {
        self.shared.lock().until.map(|t| t.saturating_duration_since(Instant::now()))
    }

    /// 依頼を足した後に呼ぶ。断られて止まっているときは、止まったままになる
    pub fn wake(&self) {
        self.shared.change(|_| ());
    }

    /// 一時停止を解いて列を進める。断られて止まっているときは、止まったままになる
    pub fn run_queue(&self) {
        self.shared.change(|c| c.paused = false);
    }

    /// 人が「再開」を押したとき
    pub fn resume(&self) {
        self.shared.change(|c| {
            c.paused = false;
            c.resume = true;
        });
    }

    /// 送信中の1件は終わらせてから止まる
    pub fn pause(&self) {
        self.shared.change(|c| c.paused = true);
    }

    pub fn stop(self) {
        self.shared.change(|c| c.stop = true);
        let _ = self.thread.join();
    }
}

fn run<T: Transport, C: Clock>(mut engine: Engine<T, C>, shared: &Shared) {
    loop {
        let resume = {
            let mut control = shared.lock();
            if control.stop {
                return;
            }
            control.poke = false;
            engine.paused = control.paused;
            std::mem::take(&mut control.resume)
        };
        let step = if resume { engine.resume() } else { Ok(()) }.and_then(|()| engine.step());
        // 保存できないまま続けると同じものを何度も取るので、止める
        let step = step.unwrap_or_else(|e| engine.halt(e.to_string()));
        let (state, wait) = match step {
            Step::Progress => (RunState::Running, Some(Duration::ZERO)),
            Step::Wait(d) => (RunState::Running, Some(d)),
            Step::Idle if engine.paused => (RunState::Paused, None),
            Step::Idle => (RunState::Idle, None),
            Step::Halted(_) => (RunState::Halted, None),
        };
        let mut control = shared.lock();
        control.state = state;
        control.until = wait.map(|d| Instant::now() + d);
        let idle = |c: &mut Control| !c.poke;
        match wait {
            Some(d) => drop(shared.wake.wait_timeout_while(control, d.min(RECHECK), idle)),
            None => drop(shared.wake.wait_while(control, idle)),
        }
    }
}
