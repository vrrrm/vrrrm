//! 集めたデータもメモも入った、データベースまるごとの控えを作り、戻す。

use crate::queue::{HALT_REASON, HOLD_UNTIL};
use crate::user::TEXT_SIZE;
use crate::{Store, StoreError, clock::stamp};
use jiff::{ToSpan, civil::DateTime};
use rusqlite::backup::{Backup, StepResult};
use rusqlite::{Connection, ErrorCode, OpenFlags};
use serde::Serialize;
use std::ffi::OsString;
use std::io::{self, ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::{fs, thread, time::Duration};

/// 控えに入っているものの見当。戻す前に、いまのデータと比べるために出す
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct DataSummary {
    pub races: i64,
    /// 集めた中で最も新しい開催日
    pub last_date: Option<String>,
    /// レースと選手の合計
    pub memos: i64,
    pub favorites: i64,
    /// 公式サイトから最後に取った時刻
    pub fetched_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
pub struct RestorePlan {
    pub backup: DataSummary,
    pub mine: DataSummary,
}

/// 人が最後に控えを作った日時
const BACKED_UP_AT: &str = "backed_up_at";
/// この日時までは、控えを作るように知らせない
const BACKUP_LATER: &str = "backup_later";
/// 控えを作ってから、知らせるまでの日数
const BACKUP_DAYS: i64 = 30;
/// 「あとで」と言われてから、また知らせるまでの日数
const LATER_DAYS: i64 = 7;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct BackupState {
    /// 人が最後に控えを作った日時
    pub made_at: Option<String>,
    /// 控えを作るように知らせるか
    pub due: bool,
}

impl Store {
    pub fn summary(&self) -> Result<DataSummary, StoreError> {
        summary(&self.conn)
    }

    /// まるごとの写しを、まだない `path` に作る。書きかけの WAL の分も入る
    pub fn save_copy(&self, path: &Path) -> Result<DataSummary, StoreError> {
        if path.exists() {
            return Err(io::Error::from(ErrorKind::AlreadyExists).into());
        }
        let made = self.write_copy(path);
        if made.is_err() {
            let _ = fs::remove_file(path);
        }
        made
    }

    fn write_copy(&self, path: &Path) -> Result<DataSummary, StoreError> {
        self.conn.execute("VACUUM INTO ?1", [text(path)?])?;
        // SQLite は、この写しがディスクに届くのを待たない
        fs::File::options().write(true).open(path)?.sync_all()?;
        let copy = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        check(&copy)?;
        summary(&copy)
    }

    /// 人に渡す控え。写しのほうに作った日時を入れるので、そこから戻した後も、いつの控えなのかが分かる
    pub fn save_backup(&self, path: &Path, now: DateTime) -> Result<DataSummary, StoreError> {
        let made = self.save_copy(path)?;
        let marked = Connection::open(path).map_err(StoreError::from).and_then(|copy| {
            copy.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (BACKED_UP_AT, stamp(now)),
            )?;
            Ok(made)
        });
        if marked.is_err() {
            let _ = fs::remove_file(path);
        }
        marked
    }

    /// `save_backup` の控えが、人の選んだ場所に置けた
    pub fn backup_made(&self, now: DateTime) -> Result<(), StoreError> {
        self.set_setting(BACKED_UP_AT, Some(&stamp(now)))
    }

    pub fn put_off_backup(&self, now: DateTime) -> Result<(), StoreError> {
        self.set_setting(BACKUP_LATER, Some(&stamp(now.saturating_add(LATER_DAYS.days()))))
    }

    /// 控えを作った記録がないか、古いときに知らせる。なくして困るものがまだなければ、知らせない
    pub fn backup_state(&self, now: DateTime) -> Result<BackupState, StoreError> {
        let made_at = self.setting(BACKED_UP_AT)?;
        let old = made_at.as_ref().is_none_or(|at| *at <= stamp(now.saturating_sub(BACKUP_DAYS.days())));
        let waiting = self.setting(BACKUP_LATER)?.is_some_and(|until| stamp(now) < until);
        let mine = self.summary()?;
        let empty = mine.races + mine.memos + mine.favorites == 0;
        Ok(BackupState { made_at, due: old && !waiting && !empty })
    }

    /// 控えを `staged` に写し、いまの版で使える形にして、中身を比べる。控えにも、いまのデータにも手を付けない
    pub fn plan_restore(&self, source: &Path, staged: &Path) -> Result<RestorePlan, StoreError> {
        discard(staged)?;
        let plan = self.stage(source, staged);
        if plan.is_err() {
            let _ = discard(staged);
        }
        plan
    }

    fn stage(&self, source: &Path, staged: &Path) -> Result<RestorePlan, StoreError> {
        let same = |mine: &str| Some(fs::canonicalize(mine).ok()? == fs::canonicalize(source).ok()?);
        if self.conn.path().and_then(same) == Some(true) {
            return Err(bad("いま使っているデータです"));
        }
        let mut head = Vec::new();
        fs::File::open(source)?.take(16).read_to_end(&mut head)?;
        if head != b"SQLite format 3\0" {
            return Err(bad("vrrrm のデータではありません"));
        }
        // フォルダごと写した控えでは、最後のほうが -wal に残っている
        for suffix in ["", "-wal"] {
            let mut from = match fs::File::open(beside(source, suffix)) {
                Err(e) if e.kind() == ErrorKind::NotFound && !suffix.is_empty() => continue,
                from => from?,
            };
            // fs::copy は「読み取り専用」も写すので、写しに書けなくなる
            io::copy(&mut from, &mut fs::File::create(beside(staged, suffix))?)?;
        }
        {
            let conn = Connection::open(staged)?;
            check(&conn)?;
            // 表のない、ほかのアプリのデータを開くと、そこに表を作ってしまう
            let ours: bool = conn.query_row(
                "SELECT COUNT(*) = 3 AND (SELECT user_version FROM pragma_user_version) > 0 FROM sqlite_master
                  WHERE type = 'table' AND name IN ('raw_responses', 'resource_state', 'user_favorites')",
                [],
                |r| r.get(0),
            )?;
            if !ours {
                return Err(bad("vrrrm のデータではありません"));
            }
        }
        let mut store = Store::open(staged).map_err(|e| match e {
            StoreError::TooNew { .. } => StoreError::NewBackup,
            e => e,
        })?;
        if store.needs_rebuild()? {
            store.rebuild()?;
        }
        Ok(RestorePlan { backup: store.summary()?, mine: self.summary()? })
    }

    /// `plan_restore` で用意した `staged` の中身に入れ替える。いまのデータは、先に `kept` に残す。
    /// 途中で失敗したら、何も変わらない。同じデータベースを開いているほかの接続からも、新しい中身が見える
    pub fn restore(&mut self, staged: &Path, kept: &Path) -> Result<(), StoreError> {
        if !staged.exists() {
            return Err(bad("用意した写しがありません。控えを選び直してください"));
        }
        self.save_copy(kept)?;
        if let Err(e) = self.carry_over(staged).and_then(|()| self.replace_with(staged)) {
            // いまのデータが無事なときだけ、要らなくなった写しを消す
            if check(&self.conn).is_ok() {
                let _ = fs::remove_file(kept);
            }
            return Err(e);
        }
        // 入れ替えは済んだ。消せなくても、次に用意するときに消す
        let _ = discard(staged);
        Ok(())
    }

    /// 送った記録、待っている依頼、止まっている理由は、この PC と公式サイトの間の、いまのこと。
    /// 控えの時点に戻すと、1日に送る数の上限も、止めた理由も忘れてしまう。文字の大きさも、この PC の画面に合わせたもの
    fn carry_over(&mut self, staged: &Path) -> Result<(), StoreError> {
        self.conn.execute("ATTACH ?1 AS staged", [text(staged)?])?;
        let keys = format!("key IN ('{HALT_REASON}', '{HOLD_UNTIL}', '{TEXT_SIZE}')");
        let copied = self.conn.transaction().and_then(|tx| {
            tx.execute_batch(&format!(
                "INSERT INTO staged.request_log SELECT * FROM main.request_log EXCEPT SELECT * FROM staged.request_log;
                 DELETE FROM staged.collect_tasks;
                 INSERT INTO staged.collect_tasks SELECT * FROM main.collect_tasks;
                 DELETE FROM staged.user_alerts;
                 INSERT INTO staged.user_alerts SELECT * FROM main.user_alerts;
                 DELETE FROM staged.settings WHERE {keys};
                 INSERT INTO staged.settings SELECT * FROM main.settings WHERE {keys};"
            ))?;
            tx.commit()
        });
        self.conn.execute_batch("DETACH staged")?;
        Ok(copied?)
    }

    fn replace_with(&mut self, staged: &Path) -> Result<(), StoreError> {
        let from = Connection::open(staged)?;
        let backup = Backup::new(&from, &mut self.conn)?;
        // 1度で終わらせるので、途中の中身がほかの接続から見えることはない
        for _ in 0..50 {
            if backup.step(-1)? == StepResult::Done {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(100));
        }
        Err(StoreError::Busy)
    }
}

/// 用意した写しを消す。なければ何もしない
pub fn discard(staged: &Path) -> Result<(), StoreError> {
    for suffix in ["", "-wal", "-shm"] {
        match fs::remove_file(beside(staged, suffix)) {
            Err(e) if e.kind() != ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        }
    }
    Ok(())
}

fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(suffix);
    name.into()
}

fn text(path: &Path) -> Result<&str, StoreError> {
    path.to_str().ok_or_else(|| bad("場所の名前に、使えない文字があります"))
}

fn bad(reason: &str) -> StoreError {
    StoreError::BadBackup(reason.to_owned())
}

fn check(conn: &Connection) -> Result<(), StoreError> {
    match conn.query_row("PRAGMA integrity_check(1)", [], |r| r.get::<_, String>(0)) {
        Ok(found) if found == "ok" => Ok(()),
        Ok(_) => Err(bad("壊れています")),
        Err(e) => match e.sqlite_error_code() {
            Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase) => Err(bad("壊れています")),
            _ => Err(e.into()),
        },
    }
}

fn summary(conn: &Connection) -> Result<DataSummary, StoreError> {
    Ok(conn.query_row(
        "SELECT (SELECT COUNT(*) FROM races), (SELECT MAX(race_date) FROM races),
                (SELECT COUNT(*) FROM user_race_memos) + (SELECT COUNT(*) FROM user_player_memos),
                (SELECT COUNT(*) FROM user_favorites), (SELECT MAX(last_seen_at) FROM raw_responses)",
        [],
        |r| {
            Ok(DataSummary {
                races: r.get(0)?,
                last_date: r.get(1)?,
                memos: r.get(2)?,
                favorites: r.get(3)?,
                fetched_at: r.get(4)?,
            })
        },
    )?)
}
