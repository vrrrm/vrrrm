//! メモとお気に入りの書き出しと取り込み。

use jiff::civil::{DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use serde_json::{Value, json};
use store::{Exported, Imported, Store, StoreError};

fn at(hour: i8) -> DateTime {
    date(2026, 12, 31).at(hour, 0, 0, 0)
}

fn export(s: &Store) -> Value {
    serde_json::from_str(&s.export_user_data(at(20)).unwrap().0).unwrap()
}

fn store() -> Store {
    let s = Store::open_in_memory().unwrap();
    s.set_favorite("0004", true, at(9)).unwrap();
    s.set_favorite("0001", true, at(10)).unwrap();
    s.set_memo(&fixtures::key(1), "展開メモ\n2行目 \"引用\"", at(11)).unwrap();
    s.set_memo(&fixtures::key(12), "🏍 最終", at(12)).unwrap();
    s.set_player_memo("0004", "雨に強い", at(12)).unwrap();
    s
}

#[test]
fn an_empty_app_becomes_the_same_as_the_original() {
    let from = store();
    let (text, count) = from.export_user_data(at(20)).unwrap();
    assert_eq!(count, Exported { memos: 3, favorites: 2 });

    let mut to = Store::open_in_memory().unwrap();
    let done = to.import_user_data(&text).unwrap();
    assert_eq!(done, Imported { memos_added: 3, favorites_added: 2, ..Imported::default() });
    assert_eq!(export(&to), export(&from), "書いた時刻と入れた時刻も同じ");
    assert_eq!(to.memo(&fixtures::key(1)).unwrap(), from.memo(&fixtures::key(1)).unwrap());

    // もう一度取り込んでも変わらない
    let again = to.import_user_data(&format!("\u{feff}{text}")).unwrap();
    assert_eq!(again, Imported { memos_kept: 3, favorites_kept: 2, ..Imported::default() });
    assert_eq!(export(&to), export(&from));
}

#[test]
fn the_newer_memo_wins_and_nothing_is_removed() {
    let text = store().export_user_data(at(20)).unwrap().0;
    let mut mine = Store::open_in_memory().unwrap();
    let only_here = RaceKey::new(6, date(2026, 11, 1), 3).unwrap();
    mine.set_memo(&fixtures::key(1), "古い", at(10)).unwrap();
    mine.set_memo(&fixtures::key(12), "新しい", at(13)).unwrap();
    mine.set_memo(&only_here, "手元だけ", at(1)).unwrap();
    mine.set_player_memo("0004", "雨に弱い", at(11)).unwrap();
    mine.set_player_memo("0009", "手元だけ", at(1)).unwrap();
    mine.set_favorite("0004", true, at(15)).unwrap();
    mine.set_favorite("0009", true, at(15)).unwrap();

    let done = mine.import_user_data(&text).unwrap();
    let want =
        Imported { memos_added: 0, memos_updated: 2, memos_kept: 1, favorites_added: 1, favorites_kept: 1 };
    assert_eq!(done, want);
    let memo = |k| mine.memo(&k).unwrap();
    assert_eq!(memo(fixtures::key(1)).as_deref(), Some("展開メモ\n2行目 \"引用\""));
    assert_eq!(memo(fixtures::key(12)).as_deref(), Some("新しい"));
    assert_eq!(memo(only_here).as_deref(), Some("手元だけ"));
    let memo = |code| mine.player_memo(code).unwrap();
    assert_eq!((memo("0004").as_deref(), memo("0009").as_deref()), (Some("雨に強い"), Some("手元だけ")));
    assert_eq!(mine.favorites().unwrap(), ["0001", "0004", "0009"]);
}

#[test]
fn a_file_from_the_first_format_can_be_read() {
    let mut old = export(&store());
    old["format"] = json!(1);
    old.as_object_mut().unwrap().remove("playerMemos");
    let done = Store::open_in_memory().unwrap().import_user_data(&old.to_string()).unwrap();
    assert_eq!(done, Imported { memos_added: 2, favorites_added: 2, ..Imported::default() });
}

#[test]
fn collected_data_is_not_written_out() {
    let mut s = store();
    let key = fixtures::key(1);
    s.ingest(&Resource::Program(key), &fixtures::program(&key), at(8)).unwrap();
    let text = s.export_user_data(at(20)).unwrap().0;
    assert!(!text.contains("架空"), "選手の名前も入れない");
    let keys: Vec<_> = export(&s).as_object().unwrap().keys().cloned().collect();
    assert_eq!(keys, ["app", "exportedAt", "favorites", "format", "playerMemos", "raceMemos"]);
}

#[test]
fn a_broken_file_changes_nothing() {
    let good = export(&store());
    let with = |path: &str, value: Value| {
        let mut v = good.clone();
        *v.pointer_mut(path).unwrap() = value;
        v.to_string()
    };
    let cases = [
        String::new(),
        "PK\u{3}\u{4}".to_owned(),
        "[]".to_owned(),
        json!({"app": "vrrrm", "format": 1}).to_string(),
        with("/app", json!("other")),
        with("/format", json!("1")),
        with("/format", json!(0)),
        with("/favorites/1/player", json!("../x")),
        with("/raceMemos/1/date", json!("2026-02-30")),
        with("/raceMemos/1/raceNo", json!(0)),
        with("/raceMemos/1/updatedAt", json!("きのう")),
        with("/raceMemos/1/memo", json!(null)),
        with("/playerMemos/0/player", json!("")),
        with("/playerMemos/0/updatedAt", json!("")),
    ];
    for text in cases {
        let mut s = Store::open_in_memory().unwrap();
        let result = s.import_user_data(&text);
        assert!(matches!(result, Err(StoreError::BadBackup(_))), "{text}");
        let left = export(&s);
        for list in ["favorites", "raceMemos", "playerMemos"] {
            assert_eq!(left[list], json!([]), "{text}");
        }
    }
    let newer = with("/format", json!(3));
    let result = Store::open_in_memory().unwrap().import_user_data(&newer);
    assert!(matches!(result, Err(StoreError::NewBackup)));
}
