//! 見たことのない応答が来ても、原本が残り、画面の読み出しが失敗しないことを確かめる。
//!
//! 不成立や中止の応答は、起きるまで見られない。そこで、架空の応答の項目を1か所ずつ変な値に替えて、片端から取り込む。

use jiff::civil::{DateTime, date};
use parse::{RaceKey, Resource, fixtures};
use serde_json::{Map, Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use store::{BetType, PlayerFilter, RunFilter, SearchQuery, Store, StoreError};

const WORKERS: usize = 4;

fn now() -> DateTime {
    date(2026, 12, 26).at(19, 0, 0, 0)
}

fn key(race_no: i64) -> RaceKey {
    fixtures::key(race_no)
}

/// 応答の中の場所。JSON Pointer の形。同じ形の繰り返しは、初めの1つだけにする
fn places(value: &Value, at: &str, out: &mut Vec<String>) {
    out.push(at.to_owned());
    match value {
        Value::Object(map) => {
            let mut numbered = false;
            for (k, v) in map {
                let number = k.bytes().all(|b| b.is_ascii_digit());
                if !(number && std::mem::replace(&mut numbered, number)) {
                    places(v, &format!("{at}/{k}"), out);
                }
            }
        }
        Value::Array(list) => {
            if let Some(v) = list.first() {
                places(v, &format!("{at}/0"), out);
            }
        }
        _ => {}
    }
}

/// `at` を1か所だけ変えたもの。何を変えたかの名前を付ける
fn broken(body: &Value, at: &str) -> Vec<(String, Value)> {
    let mut strange =
        vec![json!(null), json!(""), json!("？"), json!(-1), json!(99), json!(i64::MAX), json!([])];
    if matches!(body.pointer(at), Some(Value::Object(_) | Value::Array(_))) {
        strange.extend([json!({}), json!([null]), json!({"1": null})]);
    }
    let mut all: Vec<(String, Value)> = strange
        .into_iter()
        .map(|v| {
            let mut copy = body.clone();
            let name = format!("{at} を {v} に");
            *copy.pointer_mut(at).unwrap() = v;
            (name, copy)
        })
        .collect();
    if let Some((parent, name)) = at.rsplit_once('/') {
        let mut copy = body.clone();
        match copy.pointer_mut(parent).unwrap() {
            Value::Object(map) => drop(map.remove(name)),
            Value::Array(list) => {
                // 同じ行が2つ来る
                let first = list[0].clone();
                list.push(first);
            }
            _ => unreachable!(),
        }
        all.push((format!("{at} を消すか、2つにする"), copy));
    }
    all
}

/// 保存する中身。予想とコメントは入れず、更新時刻だけが違うオッズは同じものとみなす
fn contents(mut body: Value) -> Value {
    parse::strip_predictions(&mut body);
    if let Some(sales) = body.get_mut("salesInfo").and_then(Value::as_object_mut) {
        sales.remove("updateDate");
    }
    body
}

/// 画面が使う読み出しをすべて呼ぶ。失敗したものの名前を返す
fn read_everything(s: &Store, bets: &[BetType]) -> Vec<String> {
    let mut failed = Vec::new();
    let mut check = |what: &str, result: Result<(), StoreError>| {
        if let Err(e) = result {
            failed.push(format!("{what}: {e}"));
        }
    };
    let day = key(1).date;
    let runs = RunFilter::default();
    check("本日の開催", s.today(now()).map(drop));
    check("月", s.day_months(None).map(drop));
    check("日", s.days(None, "2026-12").map(drop));
    check("オッズの足りない日", s.odds_gaps(None, now()).map(drop));
    check("結果の足りない日", s.result_gaps(None, now()).map(drop));
    check("件数", s.collect_plan(&[(3, day)], now()).map(drop));
    check("1日", s.day(3, day).map(drop));
    check("節", s.meeting(3, day, now()).map(drop));
    check("レース", s.race(&key(1)).map(drop));
    for bet in bets {
        check("推移", s.odds_history(&key(1), *bet).map(drop));
    }
    check("選手の一覧", s.players(&PlayerFilter::default(), 100).map(drop));
    for code in ["0001", "0004"] {
        check("選手", s.player(code, &runs, Some(50)).map(drop));
        check("未収集", s.uncollected(code, &runs).map(drop));
    }
    check("比較", s.compare(["0001", "0002"], &runs).map(drop));
    check("選択肢", s.search_choices().map(drop));
    check("検索", s.search(&SearchQuery::default()).map(drop));
    check("レースの検索", s.search_races(&SearchQuery::default()).map(drop));
    check("知らせ", s.alert_view(now()).map(drop));
    failed
}

fn today() -> Value {
    json!({"date": "2026-12-26 08:30:00", "today": [{
        "placeCode": 3, "placeKey": "isesaki", "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26",
        "paragraphday": 3, "title": "架空開催", "gradeCode": 0, "gradeName": "普通開催", "nowRaceNo": 1,
        "raceName": "架空特別", "distance": 3100, "raceStartTime": "20:56", "telvoteTime": "20:54",
        "liveStartTime": "10:00", "liveEndTime": "21:30", "cancelFlg": "0"}],
        "tomorrow": [{"placeCode": 2, "periodStartDate": "2026-12-25", "paragraphday": 3}],
        "next": [{"placeCode": 4, "periodStartDate": "2026-12-30", "periodEndDate": "2027-01-01"}]})
}

fn recent() -> Value {
    json!([{"placeCode": 3, "periodStartDate": "2026-12-24", "periodEndDate": "2026-12-26", "title": "架空開催",
        "raceList": [{"raceDate": "2026-12-26", "finalRaceNo": 12}, {"raceDate": "2026-12-25", "finalRaceNo": 12}]}])
}

fn players() -> Value {
    json!([{"key": "a", "playerList": [{"playerCode": "0001", "playerName": "架空　一郎",
        "playerNameKana": "カクウ　イチロウ", "placeCode": 3, "graduationCode": "30", "retireFlag": 0}]}])
}

fn profile() -> Value {
    json!({"profile": {"playerNameEn": "KAKU", "hobbyList": ["架空"]}, "winTitleList": [{"gradeName": "SG", "titleList": [{"title": "架空杯"}]}]})
}

/// `normal` を取り込んだところへ、`resource` の `at` を変えたものを続けて取り込む。
/// 試した数、読めなかった数、うまくいかなかったことを返す
fn try_all(normal: &[(Resource, Value)], resource: &Resource, at: &[String]) -> (usize, usize, Vec<String>) {
    let mut s = Store::open_in_memory().unwrap();
    for (r, b) in normal {
        s.ingest(r, b, now()).unwrap();
    }
    s.add_alert(&key(1), date(2026, 12, 26).at(9, 0, 0, 0)).unwrap();
    assert_eq!(read_everything(&s, &BetType::ALL), [""; 0]);
    let (_, body) = normal.iter().find(|(r, _)| r == resource).unwrap();
    let bets: &[BetType] =
        if matches!(resource, Resource::Odds(_)) { &BetType::ALL } else { &[BetType::Win] };
    let (mut tried, mut unreadable, mut problems) = (0, 0, Vec::new());
    for (what, strange) in at.iter().flat_map(|at| broken(body, at)) {
        tried += 1;
        let readable = match s.ingest(resource, &strange, now()) {
            Ok(_) => true,
            Err(StoreError::Parse(_)) => false,
            Err(e) => {
                problems.push(format!("{resource} の {what}: 保存: {e}"));
                false
            }
        };
        if s.latest_raw(resource).unwrap().map(contents) != Some(contents(strange)) {
            problems.push(format!("{resource} の {what}: 原本が残っていない"));
        }
        if readable {
            problems.extend(read_everything(&s, bets).iter().map(|e| format!("{resource} の {what}: {e}")));
        } else {
            unreadable += 1;
        }
    }
    // 読めなかったものの後も、画面は開く。読み取り方を変えた版では、残した原本をすべて読み直す
    problems.extend(read_everything(&s, &BetType::ALL));
    let count = s.overview().unwrap().raw_responses;
    match s.rebuild() {
        Ok(r) => assert_eq!((r.replayed + r.failed.len()) as i64, count),
        Err(e) => problems.push(format!("{resource}: 作り直し: {e}")),
    }
    problems.extend(read_everything(&s, &BetType::ALL));
    (tried, unreadable, problems)
}

#[test]
fn a_strange_answer_is_kept_and_every_screen_still_opens() {
    let race = key(1);
    let normal = [
        (Resource::HoldToday, today()),
        (Resource::HoldRecent(3), recent()),
        (Resource::Players, players()),
        (Resource::Info(race), fixtures::info(&race)),
        (Resource::Program(race), fixtures::program(&race)),
        (Resource::Result(race), fixtures::result(&race)),
        (Resource::Odds(race), fixtures::odds()),
        (Resource::Profile("0001".to_owned()), profile()),
    ];
    // オッズは取るたびに履歴が増え、読むのが遅くなるので、細かく分ける
    let parts: Vec<(&Resource, Vec<String>)> = normal
        .iter()
        .flat_map(|(resource, body)| {
            let mut at = Vec::new();
            places(body, "", &mut at);
            at.chunks(8).map(|at| (resource, at.to_vec())).collect::<Vec<_>>()
        })
        .collect();
    let next = AtomicUsize::new(0);
    let work = || {
        let mine = std::iter::from_fn(|| parts.get(next.fetch_add(1, Ordering::Relaxed)));
        mine.map(|(resource, at)| try_all(&normal, resource, at)).collect::<Vec<_>>()
    };
    // 並べすぎると、SQLite の中で待ち合って、かえって遅い
    let done = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..WORKERS).map(|_| scope.spawn(work)).collect();
        workers.into_iter().flat_map(|w| w.join().unwrap()).collect::<Vec<_>>()
    });
    let (mut tried, mut unreadable, mut problems) = (0, 0, Vec::new());
    for (t, u, p) in done {
        tried += t;
        unreadable += u;
        problems.extend(p);
    }
    assert!(tried > 2000 && unreadable > 100, "{tried} 通り、読めないもの {unreadable} 通り");
    assert!(problems.is_empty(), "{tried} 通りのうち {} 件\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn a_meeting_called_off_leaves_the_rest_readable() {
    let mut s = Store::open_in_memory().unwrap();
    let race = key(1);
    for (r, b) in
        [(Resource::Info(race), fixtures::info(&race)), (Resource::Program(race), fixtures::program(&race))]
    {
        s.ingest(&r, &b, now()).unwrap();
    }
    // 中止になると、結果のほうは何も入らないか、形ごと変わるかもしれない
    let empty: Map<String, Value> = ["raceResult", "grandNoteList", "refundInfo"]
        .map(|k| (k.to_owned(), json!([])))
        .into_iter()
        .collect();
    s.ingest(&Resource::Result(race), &Value::Object(empty), now()).unwrap();
    for body in [json!(null), json!([]), json!("中止"), json!({"cancelFlg": "1"})] {
        assert!(
            matches!(s.ingest(&Resource::Result(race), &body, now()), Err(StoreError::Parse(_))),
            "{body}"
        );
        assert_eq!(s.latest_raw(&Resource::Result(race)).unwrap(), Some(body));
    }
    assert_eq!(read_everything(&s, &BetType::ALL), [""; 0]);
    assert_eq!(s.race(&race).unwrap().unwrap().entries.len(), 8, "出走表は残る");
}

#[test]
fn an_answer_that_does_not_fit_leaves_the_tables_as_they_were() {
    let mut s = Store::open_in_memory().unwrap();
    let race = key(1);
    let (resource, body) = (Resource::Result(race), fixtures::result(&race));
    s.ingest(&Resource::Program(race), &fixtures::program(&race), now()).unwrap();
    s.ingest(&resource, &body, now()).unwrap();
    let before = s.race(&race).unwrap();

    // 同じ車番の行が2つ
    let mut twice = body.clone();
    let rows = twice["raceResult"].as_array_mut().unwrap();
    rows.push(rows[0].clone());
    let got = s.ingest(&resource, &twice, now());
    assert!(matches!(got, Err(StoreError::Parse(parse::ParseError::Unfit(_)))), "{got:?}");
    assert_eq!(s.latest_raw(&resource).unwrap(), Some(twice));
    assert_eq!(s.race(&race).unwrap(), before, "前に取れた結果は残る");

    // 表を作り直しても同じ。読めない原本が1つあっても、ほかは読む
    let rebuilt = s.rebuild().unwrap();
    assert_eq!((rebuilt.replayed, rebuilt.failed.len()), (2, 1), "{:?}", rebuilt.failed);
    assert_eq!(s.race(&race).unwrap(), before);
}
