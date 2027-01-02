//! 集めたデータまるごとの控えを作り、戻す。

use jiff::civil::{DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use rusqlite::Connection;
use std::fs;
use std::path::{Path, PathBuf};
use store::{Job, Priority, Store, StoreError};

fn at(day: i8, hour: i8) -> DateTime {
    date(2026, 12, day).at(hour, 0, 0, 0)
}

/// テストごとに別のフォルダを使い、終わったら消す
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = Self(std::env::temp_dir().join(format!("autorace-s-{}-{name}", std::process::id())));
        let _ = fs::remove_dir_all(&dir.0);
        fs::create_dir_all(&dir.0).unwrap();
        dir
    }

    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    fn files(&self) -> Vec<String> {
        let mut names: Vec<_> =
            fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
        names.retain(|n| !n.ends_with("-wal") && !n.ends_with("-shm"));
        names.sort();
        names
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn add(s: &mut Store, race: RaceKey, now: DateTime) {
    s.ingest(&Resource::Info(race), &fixtures::info(&race), now).unwrap();
    s.ingest(&Resource::Program(race), &fixtures::program(&race), now).unwrap();
    s.ingest(&Resource::Result(race), &fixtures::result(&race), now).unwrap();
}

/// 1R を集め、メモとお気に入りを1つずつ付けた
fn filled(path: &Path) -> Store {
    let mut s = Store::open(path).unwrap();
    add(&mut s, fixtures::key(1), at(27, 9));
    s.set_memo(&fixtures::key(1), "控えの前", at(27, 10)).unwrap();
    s.set_favorite("0004", true, at(27, 10)).unwrap();
    s
}

fn memo(s: &Store) -> Option<String> {
    s.memo(&fixtures::key(1)).unwrap()
}

#[test]
fn a_backup_brings_back_everything_as_it_was() {
    let dir = Dir::new("round");
    let (live, backup, staged, kept) =
        (dir.at("a.db"), dir.at("控え.db"), dir.at("staged"), dir.at("kept.db"));
    let mut s = filled(&live);
    s.log_request("控えの前に送った", at(28, 9)).unwrap();
    s.enqueue(&[Job::Today], Priority::Today, false).unwrap();
    let saved = s.save_copy(&backup).unwrap();
    assert_eq!((saved.races, saved.memos, saved.favorites), (1, 1, 1));
    assert_eq!(
        (saved.last_date.as_deref(), saved.fetched_at.as_deref()),
        (Some("2026-12-26"), Some("2026-12-27T09:00:00"))
    );
    let bytes = fs::read(&backup).unwrap();

    // 控えの後に、集めて、書き換えて、送った
    add(&mut s, fixtures::key(2), at(28, 9));
    s.set_memo(&fixtures::key(1), "控えの後", at(28, 10)).unwrap();
    s.set_player_memo("0004", "控えの後", at(28, 10)).unwrap();
    s.set_favorite("0004", false, at(28, 10)).unwrap();
    s.log_request("控えの後に送った", at(28, 10)).unwrap();
    s.clear_queue().unwrap();
    s.enqueue(&[Job::Fetch(Resource::HoldToday)], Priority::Screen, true).unwrap();
    s.add_alert(&fixtures::key(1), at(26, 8)).unwrap();
    let mut other = Store::open(&live).unwrap();
    assert_eq!(memo(&other).as_deref(), Some("控えの後"));

    let plan = s.plan_restore(&backup, &staged).unwrap();
    assert_eq!(plan.backup, saved);
    assert_eq!((plan.mine.races, plan.mine.memos, plan.mine.favorites), (2, 2, 0));
    assert_eq!(memo(&s).as_deref(), Some("控えの後"), "まだ入れ替えない");
    s.restore(&staged, &kept).unwrap();

    for store in [&s, &other] {
        assert_eq!(store.summary().unwrap(), saved, "開いたままの接続からも同じに見える");
        assert_eq!(memo(store).as_deref(), Some("控えの前"));
        assert_eq!(store.favorites().unwrap(), ["0004"]);
        assert_eq!(store.race(&fixtures::key(2)).unwrap(), None);
        // この PC から送った数と、待っている依頼は、いまのまま
        assert_eq!(store.requests_on(at(28, 12).date()).unwrap(), 2);
        assert_eq!(store.screen_jobs().unwrap(), ["hold/today"]);
        assert_eq!(store.queue_counts().unwrap().queued, 1);
        assert_eq!(store.alerts(at(26, 8)).unwrap().len(), 1);
    }
    add(&mut other, fixtures::key(3), at(28, 13));
    assert_eq!(s.summary().unwrap().races, 2, "戻した後も、どちらからも書ける");

    assert_eq!(fs::read(&backup).unwrap(), bytes, "控えは変えない");
    assert_eq!(dir.files(), ["a.db", "kept.db", "控え.db"]);
    let old = Store::open(&kept).unwrap();
    assert_eq!((memo(&old).as_deref(), old.summary().unwrap()), (Some("控えの後"), plan.mine));
}

#[test]
fn an_old_or_missing_backup_is_reminded_until_put_off() {
    let dir = Dir::new("due");
    let (backup, staged) = (dir.at("控え.db"), dir.at("staged"));
    let mut s = Store::open(&dir.at("a.db")).unwrap();
    let due = |s: &Store, now| s.backup_state(now).unwrap().due;
    assert!(!due(&s, at(27, 9)), "なくして困るものが、まだない");
    s.set_memo(&fixtures::key(1), "メモ", at(27, 9)).unwrap();
    assert_eq!(s.backup_state(at(27, 9)).unwrap(), store::BackupState { made_at: None, due: true });

    s.put_off_backup(at(27, 9)).unwrap();
    assert!(!due(&s, at(27, 9)));
    assert!(!due(&s, date(2027, 1, 3).at(8, 59, 59, 0)));
    assert!(due(&s, date(2027, 1, 3).at(9, 0, 0, 0)));

    s.save_backup(&backup, at(28, 9)).unwrap();
    assert_eq!(s.backup_state(at(28, 9)).unwrap().made_at, None, "置き終えるまでは、作ったことにしない");
    s.backup_made(at(28, 9)).unwrap();
    assert!(!due(&s, date(2027, 1, 27).at(8, 59, 59, 0)));
    assert!(due(&s, date(2027, 1, 27).at(9, 0, 0, 0)));

    // 戻した後は、その控えを作った日から数える
    s.backup_made(date(2027, 1, 20).at(9, 0, 0, 0)).unwrap();
    s.plan_restore(&backup, &staged).unwrap();
    s.restore(&staged, &dir.at("kept.db")).unwrap();
    let state = s.backup_state(date(2027, 1, 27).at(9, 0, 0, 0)).unwrap();
    assert_eq!((state.made_at.as_deref(), state.due), (Some("2026-12-28T09:00:00"), true));
    assert_eq!(memo(&s).as_deref(), Some("メモ"));
}

#[test]
fn a_halted_collector_stays_halted() {
    let dir = Dir::new("halt");
    let (backup, staged) = (dir.at("b.db"), dir.at("staged"));
    let mut s = filled(&dir.at("a.db"));
    s.set_halt_reason(Some("控えの前の理由")).unwrap();
    s.save_copy(&backup).unwrap();
    s.set_halt_reason(None).unwrap();
    s.set_hold_until(at(29, 9)).unwrap();
    s.set_keeps_predictions(true).unwrap();
    s.set_text_size(150).unwrap();
    s.plan_restore(&backup, &staged).unwrap();
    s.restore(&staged, &dir.at("kept.db")).unwrap();
    assert_eq!((s.halt_reason().unwrap(), s.hold_until().unwrap()), (None, Some(at(29, 9))));
    assert!(!s.keeps_predictions().unwrap(), "画面で選ぶ設定は、控えの時点に戻る");
    assert_eq!(s.text_size().unwrap().percent, 150, "文字の大きさは、この PC の画面に合わせたまま");
}

#[test]
fn a_copied_folder_can_be_restored_too() {
    let dir = Dir::new("folder");
    let (live, copied, staged) = (dir.at("a.db"), dir.at("写し.db"), dir.at("staged"));
    let from = filled(&live);
    // 開いたまま写したので、中身はまだ -wal にある
    fs::copy(&live, &copied).unwrap();
    fs::copy(dir.at("a.db-wal"), dir.at("写し.db-wal")).unwrap();
    let mut to = Store::open(&dir.at("空.db")).unwrap();
    let plan = to.plan_restore(&copied, &staged).unwrap();
    assert_eq!(plan.backup, from.summary().unwrap());
    assert_eq!((plan.mine.races, plan.mine.last_date, plan.mine.fetched_at), (0, None, None));
    to.restore(&staged, &dir.at("kept.db")).unwrap();
    assert_eq!(memo(&to).as_deref(), Some("控えの前"));
}

#[test]
fn a_write_protected_backup_can_be_restored() {
    let dir = Dir::new("readonly");
    let (backup, staged) = (dir.at("控え.db"), dir.at("staged"));
    let mut s = filled(&dir.at("a.db"));
    s.save_copy(&backup).unwrap();
    let protect = |on| {
        let mut permissions = fs::metadata(&backup).unwrap().permissions();
        permissions.set_readonly(on);
        fs::set_permissions(&backup, permissions).unwrap();
    };
    protect(true);
    s.set_memo(&fixtures::key(1), "控えの後", at(28, 10)).unwrap();
    let done = s.plan_restore(&backup, &staged).and_then(|_| s.restore(&staged, &dir.at("kept.db")));
    protect(false);
    done.unwrap();
    assert_eq!(memo(&s).as_deref(), Some("控えの前"));
}

#[test]
fn a_backup_of_an_older_version_is_brought_up_to_date() {
    let dir = Dir::new("old");
    let (old, staged) = (dir.at("old.db"), dir.at("staged"));
    {
        let c = Connection::open(&old).unwrap();
        c.execute_batch(include_str!("../migrations/0001_init.sql")).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        c.execute(
            "INSERT INTO user_race_memos VALUES (?1, '版1のメモ', '2026-12-27T09:00:00')",
            [fixtures::key(1).id()],
        )
        .unwrap();
    }
    let bytes = fs::read(&old).unwrap();
    let mut s = filled(&dir.at("a.db"));
    assert_eq!(s.plan_restore(&old, &staged).unwrap().backup.memos, 1);
    s.restore(&staged, &dir.at("kept.db")).unwrap();
    assert_eq!(memo(&s).as_deref(), Some("版1のメモ"));
    s.set_player_memo("0004", "版3からの表", at(28, 9)).unwrap();
    assert_eq!(fs::read(&old).unwrap(), bytes);
}

#[test]
fn what_cannot_be_restored_leaves_no_trace() {
    let dir = Dir::new("refuse");
    let live = dir.at("a.db");
    let mut s = filled(&live);
    let before = s.summary().unwrap();
    let staged = dir.at("staged");
    let refuse = |name: &str, make: &dyn Fn(&Path)| {
        let path = dir.at(name);
        make(&path);
        let bytes = fs::read(&path).ok();
        let error = s.plan_restore(&path, &staged).unwrap_err();
        assert!(!staged.exists(), "{name}");
        assert_eq!(fs::read(&path).ok(), bytes, "{name}");
        error
    };
    let reason = |e: StoreError| match e {
        StoreError::BadBackup(reason) => reason,
        e => panic!("{e}"),
    };
    let ours = |path: &Path| drop(filled(path));
    let not_ours = "vrrrm のデータではありません";
    assert_eq!(reason(refuse("a.db", &|_| ())), "いま使っているデータです");
    assert_eq!(reason(refuse("メモ.json", &|p| fs::write(p, "{\"app\": \"vrrrm\"}").unwrap())), not_ours);
    assert_eq!(reason(refuse("空", &|p| fs::write(p, "").unwrap())), not_ours);
    let another =
        |p: &Path| Connection::open(p).unwrap().execute_batch("CREATE TABLE raw_responses (a)").unwrap();
    assert_eq!(reason(refuse("ほかのアプリ.db", &another)), not_ours);
    let broken = |p: &Path| {
        ours(p);
        let mut bytes = fs::read(p).unwrap();
        let half = bytes.len() / 2;
        bytes[half..].fill(7);
        fs::write(p, bytes).unwrap();
    };
    assert_eq!(reason(refuse("壊れた.db", &broken)), "壊れています");
    let cut = |p: &Path| {
        ours(p);
        fs::write(p, &fs::read(p).unwrap()[..20_000]).unwrap();
    };
    assert_eq!(reason(refuse("途中まで.db", &cut)), "壊れています");
    let newer = |p: &Path| {
        ours(p);
        Connection::open(p).unwrap().pragma_update(None, "user_version", 99).unwrap();
    };
    assert!(matches!(refuse("新しい版.db", &newer), StoreError::NewBackup));
    assert!(matches!(refuse("ない.db", &|_| ()), StoreError::Io(_)));

    // 選ばずに入れ替えようとした。残す場所に、もう何かある
    assert_eq!(
        reason(s.restore(&staged, &dir.at("kept.db")).unwrap_err()),
        "用意した写しがありません。控えを選び直してください"
    );
    assert!(!dir.at("kept.db").exists());
    let backup = dir.at("控え.db");
    s.save_copy(&backup).unwrap();
    assert!(s.save_copy(&backup).is_err(), "前の控えに上書きしない");
    s.plan_restore(&backup, &staged).unwrap();
    assert!(s.restore(&staged, &dir.at("空")).is_err());
    assert_eq!(fs::read(dir.at("空")).unwrap(), b"");
    // 用意した写しが壊れていれば、いまのデータのまま
    fs::write(&staged, "壊れた").unwrap();
    assert!(s.restore(&staged, &dir.at("kept.db")).is_err());
    assert!(!dir.at("kept.db").exists());
    assert_eq!((s.summary().unwrap(), memo(&s).as_deref()), (before, Some("控えの前")));
}
