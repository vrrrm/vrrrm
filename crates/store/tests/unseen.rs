//! 手元の DB の原本から、まだ見たことのないコードや形を探す。公式サイトには何も送らない。
//!
//! `cargo test -p store --test unseen -- --ignored --nocapture`
//!
//! ふだんのアプリの DB を、書き込めない形で開く。別の DB を見るときは、環境変数 `AUTORACE_DB` に場所を入れる。
//! 見つかったものの意味を確かめたら、`UPDATE_KNOWN=1` を付けて実行し、`known_shapes.txt` に足す。
//! このファイルに入るのは、項目の名前と型と、コードのような決まった値だけで、集めたデータは入らない。

use flate2::read::ZlibDecoder;
use rusqlite::{Connection, OpenFlags};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// 値の種類が決まっていて、意味を確かめたい項目。ほかの項目は型だけを見る
const CODED: [&str; 14] = [
    "absent",
    "accidentName",
    "distance",
    "gradeName",
    "lapNo",
    "materializedName",
    "nighterName",
    "order",
    "preSale",
    "raceWeather",
    "status",
    "telvoteClose",
    "typeName",
    "weather",
];
/// 名前は `Code` で終わるが、種類が決まっているわけではない項目
const NOT_CODED: [&str; 4] = ["playerCode", "graduationCode", "placeCode", "motorcycleCode"];

fn is_coded(key: &str) -> bool {
    CODED.contains(&key)
        || !NOT_CODED.contains(&key)
            && ["Code", "Flg", "Flag", "flag", "Exist"].iter().any(|end| key.ends_with(end))
}

/// `result` `.raceResult[].order` `9` のような、資源の種類・場所・型か値の組
type Shape = (String, String, String);

fn walk(kind: &str, key: &str, path: &str, value: &Value, out: &mut BTreeSet<Shape>) {
    let what = match value {
        Value::Null => "null".to_owned(),
        Value::Object(map) => {
            for (k, child) in map {
                // 車番や選手コードが名前になっている所は、1つにまとめる
                let name = if k.bytes().all(|b| b.is_ascii_digit()) { "#" } else { k };
                walk(kind, name, &format!("{path}.{name}"), child, out);
            }
            "object".to_owned()
        }
        Value::Array(list) => {
            for child in list {
                walk(kind, key, &format!("{path}[]"), child, out);
            }
            if list.is_empty() { "[]" } else { "array" }.to_owned()
        }
        _ if is_coded(key) => value.to_string(),
        Value::Bool(_) => "bool".to_owned(),
        Value::Number(_) => "number".to_owned(),
        Value::String(s) if s.trim().is_empty() => "\"\"".to_owned(),
        Value::String(_) => "string".to_owned(),
    };
    out.insert((kind.to_owned(), path.to_owned(), what));
}

/// "result/3/2026-12-26/1" は "result"、"hold/today" はそのまま
fn kind_of(resource: &str) -> String {
    let keep = if resource.starts_with("hold/") { 2 } else { 1 };
    resource.split('/').take(keep).collect::<Vec<_>>().join("/")
}

fn shapes(resource: &str, body: &Value) -> BTreeSet<Shape> {
    let mut out = BTreeSet::new();
    walk(&kind_of(resource), "", "", body, &mut out);
    out
}

/// 1行が1つの場所。`種類 場所 = 型か値, …`
fn read_known(text: &str) -> BTreeSet<Shape> {
    let mut known = BTreeSet::new();
    for line in text.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let (place, values) = line.split_once(" = ").expect(line);
        let (kind, path) = place.split_once(' ').expect(line);
        for value in values.split(", ") {
            known.insert((kind.to_owned(), path.trim_start_matches('/').to_owned(), value.to_owned()));
        }
    }
    known
}

fn write_known(shapes: &BTreeSet<Shape>) -> String {
    let mut lines: BTreeMap<(&str, &str), Vec<&str>> = BTreeMap::new();
    for (kind, path, value) in shapes {
        lines.entry((kind, path)).or_default().push(value);
    }
    let head = "# 見たことのある応答の形。tests/unseen.rs が読み書きする\n";
    let body = lines.iter().map(|((kind, path), values)| format!("{kind} /{path} = {}\n", values.join(", ")));
    head.to_owned() + &body.collect::<String>()
}

/// 形だけでは分からない、確かめたい出来事
fn events(resource: &str, fetched_at: &str, body: &Value) -> Vec<String> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let mut found = Vec::new();
    match kind_of(resource).as_str() {
        "result" => {
            let rows = list(&body["raceResult"]);
            let accidents: Vec<String> =
                rows.iter().filter_map(|r| r["accidentName"].as_str().map(str::to_owned)).collect();
            if rows.is_empty() {
                found.push("結果が出る前の応答".to_owned());
            }
            if accidents.len() > 1 {
                found.push(format!("1レースに複数の事故: {}", accidents.join("、")));
            }
        }
        "hold/today" => {
            for m in list(&body["today"]) {
                let now = [&m["nowRaceNo"], &m["resultRaceNo"], &m["raceStartTime"], &m["telvoteClose"]];
                let [now, result, start, closed] = now.map(ToString::to_string);
                if now != "1" || result != "0" {
                    let place = &m["placeKey"];
                    found.push(format!(
                        "開催の途中: {place} nowRaceNo {now} / resultRaceNo {result} / 発走 {start} / 締切後 {closed}"
                    ));
                }
            }
        }
        "odds" if resource.contains(&fetched_at[..10]) => {
            found.push("開催当日に取ったオッズ".to_owned());
        }
        _ => {}
    }
    found
}

fn known_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/known_shapes.txt")
}

fn database() -> PathBuf {
    match std::env::var_os("AUTORACE_DB") {
        Some(path) => path.into(),
        None => Path::new(&std::env::var_os("APPDATA").expect("AUTORACE_DB に DB の場所を入れてください"))
            .join("io.github.vrrrm.vrrrm/autorace.db"),
    }
}

#[test]
#[ignore = "手元の DB が必要"]
fn unseen_codes_and_shapes_are_listed() {
    // 開発版で開くと DB の版が上がり、入れてあるアプリで開けなくなることがあるので、書き込めない形で開く
    let db = Connection::open_with_flags(database(), OpenFlags::SQLITE_OPEN_READ_ONLY).unwrap();
    let known = read_known(&std::fs::read_to_string(known_file()).unwrap_or_default());
    let mut seen = BTreeSet::new();
    let mut new: BTreeMap<Shape, String> = BTreeMap::new();
    let mut noted: BTreeMap<String, (usize, String)> = BTreeMap::new();
    let mut count = 0;

    let mut stmt =
        db.prepare("SELECT resource, fetched_at, body_z FROM raw_responses ORDER BY raw_id").unwrap();
    let mut rows = stmt.query([]).unwrap();
    while let Some(row) = rows.next().unwrap() {
        let (resource, fetched_at): (String, String) = (row.get(0).unwrap(), row.get(1).unwrap());
        let body: Value =
            serde_json::from_reader(ZlibDecoder::new(&row.get::<_, Vec<u8>>(2).unwrap()[..])).unwrap();
        for event in events(&resource, &fetched_at, &body) {
            noted.entry(event).or_insert_with(|| (0, format!("{resource}、{fetched_at}"))).0 += 1;
        }
        for shape in shapes(&resource, &body) {
            if !known.contains(&shape) {
                new.entry(shape.clone()).or_insert_with(|| resource.clone());
            }
            seen.insert(shape);
        }
        count += 1;
    }
    println!("{count} 件の応答を読みました");
    for (event, (times, example)) in &noted {
        println!("[出来事] {event}: {times} 件(例 {example})");
    }
    for ((kind, path, value), example) in &new {
        println!("[見たことがない] {kind} {path} = {value}(例 {example})");
    }
    if std::env::var_os("UPDATE_KNOWN").is_some() {
        let all = known.union(&seen).cloned().collect();
        std::fs::write(known_file(), write_known(&all)).unwrap();
        println!("{} 種類を known_shapes.txt に足しました", new.len());
        return;
    }
    assert!(new.is_empty(), "見たことのないものが {} 種類あります", new.len());
}

#[test]
fn codes_are_told_apart_by_value_and_the_rest_by_type() {
    let body = json!({"raceResult": [
        {"order": 1, "accidentName": null, "playerCode": "0001", "raceTime": "3.4"},
        {"order": 9, "accidentName": "落車", "playerCode": "0002", "raceTime": ""}
    ], "laps": {"1": 2, "8": 3}, "none": []});
    let got: Vec<String> = shapes("result/3/2026-12-26/1", &body)
        .into_iter()
        .map(|(kind, path, value)| format!("{kind} {path} = {value}"))
        .collect();
    assert_eq!(
        got,
        [
            "result  = object",
            "result .laps = object",
            "result .laps.# = number",
            "result .none = []",
            "result .raceResult = array",
            "result .raceResult[] = object",
            "result .raceResult[].accidentName = \"落車\"",
            "result .raceResult[].accidentName = null",
            "result .raceResult[].order = 1",
            "result .raceResult[].order = 9",
            "result .raceResult[].playerCode = string",
            "result .raceResult[].raceTime = \"\"",
            "result .raceResult[].raceTime = string",
        ]
    );
}

#[test]
fn the_known_list_can_be_read_back() {
    let mut all = shapes("hold/today", &json!({"today": [{"gradeCode": 1, "gradeName": "SG"}]}));
    all.extend(shapes("players", &json!([{"playerList": []}])));
    assert_eq!(read_known(&write_known(&all)), all);
    // 入れてあるファイルも読める
    let known = std::fs::read_to_string(known_file()).unwrap();
    assert_eq!(write_known(&read_known(&known)), known);
}

#[test]
fn things_to_look_at_are_pointed_out() {
    let at = "2026-12-26T10:00:00";
    let result = "result/3/2026-12-26/1";
    assert_eq!(events(result, at, &json!({"raceResult": []})).len(), 1);
    let rows = |names: [Value; 2]| json!({"raceResult": names.map(|n| json!({"accidentName": n}))});
    assert!(events(result, at, &rows([json!(null), json!("落車")])).is_empty());
    let two = events(result, at, &rows([json!("落車"), json!("他落")]));
    assert_eq!(two, ["1レースに複数の事故: 落車、他落"]);
    let today = |now: i64| json!({"today": [{"placeKey": "x", "nowRaceNo": now, "resultRaceNo": 0}]});
    assert!(events("hold/today", at, &today(1)).is_empty());
    assert_eq!(events("hold/today", at, &today(2)).len(), 1);
    assert_eq!(events("odds/3/2026-12-26/1", at, &json!({})).len(), 1);
    assert!(events("odds/3/2026-12-25/1", at, &json!({})).is_empty());
}
