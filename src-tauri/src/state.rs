use crate::USER_AGENT;
use collector::{Collector, Http, Limits, RunState, SystemClock};
use std::path::{Path, PathBuf};
use std::{error::Error, sync::Mutex};
use store::{Job, Priority, Resource, Store, StoreError};

/// 画面に返す答え。失敗の理由は、そのまま表示できる文にする
pub type Answer<T> = Result<T, String>;

/// 開けなかったときも画面を出し、理由を見せる
pub struct AppState {
    path: PathBuf,
    store: Mutex<Result<Store, String>>,
    collector: Result<Collector, String>,
    /// 最後の通知を出せなかった理由
    alert_error: Mutex<Option<String>>,
}

impl AppState {
    pub fn open(path: &Path) -> Self {
        let store = open_store(path).map_err(|e| e.to_string());
        // 控えを選んだまま閉じたとき、写しが残っている
        let _ = store::discard(&staged(path));
        let collector = match &store {
            Ok(_) => start_collector(path).map_err(|e| e.to_string()),
            Err(e) => Err(e.clone()),
        };
        Self { path: path.to_owned(), store: Mutex::new(store), collector, alert_error: Mutex::default() }
    }

    /// データベースの場所
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 控えから戻す前に、写しを置いて確かめる場所
    pub fn staged(&self) -> PathBuf {
        staged(&self.path)
    }

    pub fn with_store<T>(&self, f: impl FnOnce(&mut Store) -> Result<T, StoreError>) -> Answer<T> {
        let mut guard =
            self.store.lock().map_err(|_| "内部エラーが起きました。アプリを再起動してください".to_owned())?;
        f(guard.as_mut().map_err(|e| e.clone())?).map_err(|e| e.to_string())
    }

    pub fn collector(&self) -> Answer<&Collector> {
        self.collector.as_ref().map_err(Clone::clone)
    }

    pub fn alert_error(&self) -> Option<String> {
        self.alert_error.lock().ok()?.clone()
    }

    pub fn set_alert_error(&self, error: Option<String>) {
        if let Ok(mut last) = self.alert_error.lock() {
            *last = error;
        }
    }

    fn collecting(&self) -> bool {
        self.collector().is_ok_and(|c| c.state() == RunState::Running)
            || self.with_store(|s| s.screen_jobs()).is_ok_and(|jobs| !jobs.is_empty())
    }

    /// `then` は、収集が終わってからすること(例「更新して」)
    pub fn refuse_while_collecting(&self, then: &str) -> Answer<()> {
        if self.collecting() {
            return Err(format!("収集の途中です。終わるのを待つか、一時停止してから{then}ください"));
        }
        Ok(())
    }

    pub fn pause_if_collecting(&self) {
        if let Ok(collector) = self.collector()
            && self.collecting()
        {
            collector.pause();
        }
    }

    /// 依頼を並べて、すぐに始める
    pub fn collect(&self, jobs: &[Job], priority: Priority) -> Answer<()> {
        let collector = self.collector()?;
        self.with_store(|s| s.enqueue(jobs, priority, false))?;
        collector.run_queue();
        Ok(())
    }

    /// 画面のボタンで、保存済みでも取り直す。残りの依頼が一時停止中でも送り、その再開はしない
    pub fn fetch_now(&self, resources: impl IntoIterator<Item = Resource>) -> Answer<()> {
        let collector = self.collector()?;
        if collector.state() == RunState::Halted {
            return Err("収集が止まっています。「データ収集」で理由を確かめて、再開してください".to_owned());
        }
        let jobs: Vec<Job> = resources.into_iter().map(Job::Fetch).collect();
        self.with_store(|s| s.enqueue(&jobs, Priority::Screen, true))?;
        collector.wake();
        Ok(())
    }
}

fn staged(path: &Path) -> PathBuf {
    path.with_extension("restore")
}

fn open_store(path: &Path) -> Result<Store, StoreError> {
    let mut store = Store::open(path)?;
    if store.needs_rebuild()? {
        store.rebuild()?;
    }
    Ok(store)
}

fn start_collector(path: &Path) -> Result<Collector, Box<dyn Error>> {
    let site = site()?;
    // 画面の読み書きを待たせないように、収集は別の接続を使う
    let store = Store::open(path)?;
    let http = Http::new(&site, USER_AGENT);
    let lock = path.with_extension("lock");
    Ok(Collector::start(store, http, SystemClock::default(), Limits::default(), &lock)?)
}

/// 開発版だけは、環境変数で自分の PC の中の偽サーバーに向けられる
pub fn site() -> Result<String, String> {
    match std::env::var("AUTORACE_SITE") {
        Ok(url) if cfg!(debug_assertions) => {
            // 書き間違いで本物のサイトに送らないよう、合わなければ始めない
            if url.starts_with("http://127.0.0.1:") {
                Ok(url)
            } else {
                Err(format!("AUTORACE_SITE には http://127.0.0.1:ポート だけを指定できます: {url}"))
            }
        }
        _ => Ok(collector::SITE.to_owned()),
    }
}
