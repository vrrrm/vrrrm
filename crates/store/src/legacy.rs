//! 旧アプリ(No Brakeeeeeeee)のデータを取り込む。旧アプリの DB は読むだけで、書き換えない。
//!
//! レースのデータは、旧アプリの表から公式の応答と同じ形に組み立てて原本に入れる。
//! 解析も、作り直しも、取り直しの判断も、収集したものと同じ道を通る。

use crate::{Store, StoreError, clock::stamp, policy, raw, replay};
use jiff::civil::DateTime;
use parse::{BetType, PARSER_VERSION, RaceKey, Resource};
use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension, Params, types::ValueRef};
use serde::Serialize;
use serde_json::{Map, Value, json};
use std::path::Path;

/// どの版にもある表
const TABLES: [&str; 5] = ["holds", "programs", "race_results", "race_infos", "players"];
/// 途中の版で増えた表。なければ空とみなす
const LATER_TABLES: [(&str, &str); 5] = [
    ("player_favorites", "player_code, created_at"),
    ("race_memos", "place_code, race_date, race_no, memo, updated_at"),
    (
        "race_refunds",
        "place_code, race_date, race_no, bet_type, seq, combo, finish_order, refund, popularity, votes,
         type_code, type_name",
    ),
    ("race_odds", "place_code, race_date, race_no, bet_type, combo, odds"),
    (
        "race_odds_meta",
        "place_code, race_date, race_no, sales_json, expect_json, pop_json, player_stats_json, comment,
         fetched_at",
    ),
];

pub struct Legacy {
    conn: Connection,
}

/// 旧アプリの DB に入っているもの
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct LegacySummary {
    pub favorites: i64,
    pub memos: i64,
    /// 出走表・結果・オッズのあるレースの数
    pub programs: i64,
    pub results: i64,
    pub odds: i64,
    pub first_date: Option<String>,
    pub last_date: Option<String>,
}

/// 取り込んだ数
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub favorites: i64,
    pub memos: i64,
    /// 新しいアプリに別のメモがあるので、入れなかったもの
    pub other_memos: i64,
    pub programs: i64,
    pub results: i64,
    pub odds: i64,
    /// 読めないので飛ばしたもの
    pub unreadable: i64,
}

impl Legacy {
    pub fn open(path: &Path) -> Result<Self, StoreError> {
        if !path.is_file() {
            return Err(StoreError::NoFile(path.display().to_string()));
        }
        let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let has = |table: &str| {
            conn.query_row(
                "SELECT EXISTS (SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1)",
                [table],
                |r| r.get::<_, bool>(0),
            )
        };
        for table in TABLES {
            match has(table) {
                Ok(true) => {}
                Err(e) if e.sqlite_error_code() != Some(ErrorCode::NotADatabase) => return Err(e.into()),
                _ => return Err(StoreError::NotLegacy(path.display().to_string())),
            }
        }
        for (table, columns) in LATER_TABLES {
            if !has(table)? {
                // 一時的な表なので、旧アプリの DB には残らない
                conn.execute_batch(&format!("CREATE TEMP TABLE {table} ({columns})"))?;
            }
        }
        Ok(Self { conn })
    }

    pub fn summary(&self) -> Result<LegacySummary, StoreError> {
        Ok(self.conn.query_row(
            "SELECT (SELECT COUNT(*) FROM player_favorites),
                    (SELECT COUNT(*) FROM race_memos),
                    (SELECT COUNT(*) FROM programs),
                    (SELECT COUNT(*) FROM (SELECT DISTINCT place_code, race_date, race_no FROM race_results)),
                    (SELECT COUNT(*) FROM race_odds_meta),
                    MIN(race_date), MAX(race_date)
               FROM (SELECT race_date FROM programs UNION SELECT race_date FROM race_results
                     UNION SELECT race_date FROM race_odds_meta)",
            [],
            |r| {
                Ok(LegacySummary {
                    favorites: r.get(0)?,
                    memos: r.get(1)?,
                    programs: r.get(2)?,
                    results: r.get(3)?,
                    odds: r.get(4)?,
                    first_date: r.get(5)?,
                    last_date: r.get(6)?,
                })
            },
        )?)
    }
}

impl Store {
    /// 何度実行しても同じ結果になる。新しいアプリにあるものは変えない。失敗したら何も入れない
    pub fn import_legacy(
        &mut self,
        old: &Legacy,
        with_races: bool,
        now: DateTime,
    ) -> Result<Imported, StoreError> {
        let keep_predictions = self.keeps_predictions()?;
        // 旧アプリが動いていても、同じ時点の内容を読み通す
        let old = old.conn.unchecked_transaction()?;
        let tx = self.conn.transaction()?;
        let places = tx
            .prepare("SELECT place_code FROM venues")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let done = Imported::default();
        let mut import = Import { old: &old, new: &tx, now, keep_predictions, places, done };
        import.favorites()?;
        import.memos()?;
        if with_races {
            import.players()?;
            import.races()?;
            // 古い内容が新しい内容を上書きしないように、取得した順に作り直す
            replay(&tx)?;
        }
        let done = import.done;
        tx.commit()?;
        Ok(done)
    }
}

struct Import<'a> {
    old: &'a Connection,
    new: &'a Connection,
    now: DateTime,
    keep_predictions: bool,
    /// レースを保存できる場
    places: Vec<u8>,
    done: Imported,
}

/// 原本に入れるものの出どころ
#[derive(Clone, Copy, PartialEq)]
enum Source {
    /// 旧アプリが応答をそのまま残していた
    Response,
    /// 旧アプリの表から組み立てた
    Rebuilt,
}

impl Import<'_> {
    fn favorites(&mut self) -> Result<(), StoreError> {
        for row in objects(self.old, "SELECT player_code, created_at FROM player_favorites", [])? {
            let Some(code) = row.get("player_code").and_then(Value::as_str).filter(|c| !c.is_empty()) else {
                self.done.unreadable += 1;
                continue;
            };
            self.done.favorites += self.new.execute(
                "INSERT INTO user_favorites (player_code, created_at) VALUES (?1, ?2) ON CONFLICT DO NOTHING",
                (code, stamp(self.time(row.get("created_at")))),
            )? as i64;
        }
        Ok(())
    }

    fn memos(&mut self) -> Result<(), StoreError> {
        let sql = "SELECT place_code, race_date, race_no, memo, updated_at FROM race_memos";
        for row in objects(self.old, sql, [])? {
            let memo = row.get("memo").and_then(Value::as_str);
            let (Some(race), Some(memo)) = (race_key(&row), memo) else {
                self.done.unreadable += 1;
                continue;
            };
            let added = self.new.execute(
                "INSERT INTO user_race_memos (race_id, memo, updated_at) VALUES (?1, ?2, ?3) ON CONFLICT DO NOTHING",
                (race.id(), memo, stamp(self.time(row.get("updated_at")))),
            )? as i64;
            self.done.memos += added;
            if added == 0 {
                self.done.other_memos += self.new.query_row(
                    "SELECT memo <> ?2 FROM user_race_memos WHERE race_id = ?1",
                    (race.id(), memo),
                    |r| r.get::<_, i64>(0),
                )?;
            }
        }
        Ok(())
    }

    /// お気に入りの選手の名前が分かるように、選手の一覧も入れる
    fn players(&mut self) -> Result<(), StoreError> {
        let list = objects(
            self.old,
            "SELECT player_code AS playerCode, player_name AS playerName, player_name_kana AS playerNameKana,
                    NULLIF(place_code, 0) AS placeCode
               FROM players WHERE player_code <> '' AND player_name <> '' ORDER BY player_code",
            [],
        )?;
        if list.is_empty() {
            return Ok(());
        }
        let at: Option<String> =
            self.old.query_row("SELECT MAX(fetched_at) FROM players", [], |r| r.get(0))?;
        let body = json!([{"key": "", "playerList": list}]);
        self.save(&Resource::Players, body, at.map(Value::from).as_ref(), Source::Rebuilt)?;
        Ok(())
    }

    fn races(&mut self) -> Result<(), StoreError> {
        // 旧アプリの表は (場, 日付, レース番号) で始まる索引を持つ
        let of_race = |table: &str| {
            format!(
                "SELECT place_code, race_date, race_no, MAX(fetched_at) AS fetched_at FROM {table}
                  GROUP BY place_code, race_date, race_no"
            )
        };
        let any = format!(
            "({} UNION ALL {} UNION ALL {})",
            of_race("race_infos"),
            of_race("programs"),
            of_race("race_results")
        );
        self.each(&of_race(&any), Resource::Info, Source::Rebuilt, info)?;
        self.done.programs = self.each(&of_race("programs"), Resource::Program, Source::Response, program)?;
        self.done.results = self.each(&of_race("race_results"), Resource::Result, Source::Rebuilt, result)?;
        self.done.odds = self.each(&of_race("race_odds_meta"), Resource::Odds, Source::Rebuilt, odds)?;
        Ok(())
    }

    /// `sql` のレースごとに `build` で応答を作って入れる。入れた数を返す
    fn each(
        &mut self,
        sql: &str,
        resource: fn(RaceKey) -> Resource,
        source: Source,
        build: fn(&Connection, &RaceKey) -> Result<Option<Value>, StoreError>,
    ) -> Result<i64, StoreError> {
        let mut saved = 0;
        for row in objects(self.old, sql, [])? {
            let Some(race) = race_key(&row).filter(|r| self.places.contains(&r.place)) else {
                self.done.unreadable += 1;
                continue;
            };
            let Some(body) = build(self.old, &race)? else { continue };
            saved += i64::from(self.save(&resource(race), body, row.get("fetched_at"), source)?);
        }
        Ok(saved)
    }

    /// 新しいアプリで取ったものがなければ入れる。入れたら真
    fn save(
        &mut self,
        resource: &Resource,
        mut body: Value,
        fetched_at: Option<&Value>,
        source: Source,
    ) -> Result<bool, StoreError> {
        let known = "SELECT EXISTS (SELECT 1 FROM raw_responses WHERE resource = ?1)";
        if self.new.prepare_cached(known)?.query_row([resource.to_string()], |r| r.get(0))? {
            return Ok(false);
        }
        if !self.keep_predictions {
            parse::strip_predictions(&mut body);
        }
        match parse::parse(resource, &body) {
            Ok(parsed) if parsed.is_blank() => return Ok(false),
            Ok(_) => {}
            Err(_) => {
                self.done.unreadable += 1;
                return Ok(false);
            }
        }
        let at = self.time(fetched_at);
        let raw = raw::save(self.new, resource, &body, at)?;
        policy::record(self.new, resource, Some(raw.id), false, PARSER_VERSION, at)?;
        if source == Source::Rebuilt {
            self.new.execute("UPDATE raw_responses SET imported = 1 WHERE raw_id = ?1", [raw.id])?;
            // 欠けた項目があるので、次にその日を集めるときに一度だけ取り直す
            self.new.execute(
                "UPDATE resource_state SET state = 'provisional' WHERE resource = ?1",
                [resource.to_string()],
            )?;
        }
        Ok(true)
    }

    /// 旧アプリの時刻は "2026-11-10 12:34:56"
    fn time(&self, text: Option<&Value>) -> DateTime {
        text.and_then(Value::as_str).and_then(|s| s.parse().ok()).unwrap_or(self.now)
    }
}

fn race_key(row: &Map<String, Value>) -> Option<RaceKey> {
    let date = row.get("race_date")?.as_str()?.parse().ok()?;
    RaceKey::new(row.get("place_code")?.as_i64()?, date, row.get("race_no")?.as_i64()?).ok()
}

/// 行を、列の名前をキーにした JSON にする。型の違う値が入っていても、読み方はパーサーに任せる
fn objects(conn: &Connection, sql: &str, params: impl Params) -> Result<Vec<Map<String, Value>>, StoreError> {
    let mut stmt = conn.prepare_cached(sql)?;
    let names: Vec<String> = stmt.column_names().map(str::to_owned).collect();
    let mut rows = stmt.query(params)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut object = Map::new();
        for (i, name) in names.iter().enumerate() {
            let value = match row.get_ref(i)? {
                ValueRef::Null | ValueRef::Blob(_) => continue,
                ValueRef::Integer(n) => n.into(),
                ValueRef::Real(n) => n.into(),
                ValueRef::Text(t) => String::from_utf8_lossy(t).into(),
            };
            object.insert(name.clone(), value);
        }
        out.push(object);
    }
    Ok(out)
}

fn of(race: &RaceKey) -> (u8, String, u8) {
    (race.place, race.date.to_string(), race.race_no)
}

fn program(old: &Connection, race: &RaceKey) -> Result<Option<Value>, StoreError> {
    let text: Option<String> = old
        .prepare_cached(
            "SELECT json FROM programs WHERE place_code = ?1 AND race_date = ?2 AND race_no = ?3",
        )?
        .query_row(of(race), |r| r.get(0))
        .optional()?;
    // 壊れていれば、読めないものとして数える
    Ok(text.map(|t| serde_json::from_str(&t).unwrap_or(Value::Null)))
}

/// レース情報と開催を合わせる。旧アプリは値がないことを空文字か 0 で残していた。
/// 走路状態の 0 は「良」とも「未発表」とも取れるので使わない
fn info(old: &Connection, race: &RaceKey) -> Result<Option<Value>, StoreError> {
    let rows = objects(
        old,
        "SELECT h.place_code AS placeCode, h.period_start AS periodStartDate, h.period_end AS periodEndDate,
                h.nighter_name AS nighterName,
                COALESCE(NULLIF(i.grade_name, ''), h.grade_name) AS gradeName,
                COALESCE(NULLIF(i.title, ''), h.title) AS title,
                COALESCE(NULLIF(i.paragraphday, 0), NULLIF(h.paragraphday, 0)) AS paragraphday,
                i.race_name AS raceName, i.race_class AS classCode, NULLIF(i.distance, 0) AS distance,
                i.weather AS weather, i.race_weather AS raceWeather, i.temp AS temp, i.humid AS humid,
                i.roadtemp AS roadtemp, NULLIF(i.situation_code, 0) AS situationCode,
                i.race_start_time AS raceStartTime, i.final_race_no AS finalRaceNo
           FROM holds h LEFT JOIN race_infos i
             ON i.place_code = h.place_code AND i.race_date = h.race_date AND i.race_no = ?3
          WHERE h.place_code = ?1 AND h.race_date = ?2 AND h.period_start <> ''",
        of(race),
    )?;
    Ok(rows.into_iter().next().map(Value::Object))
}

fn result(old: &Connection, race: &RaceKey) -> Result<Option<Value>, StoreError> {
    let rows = objects(
        old,
        "SELECT ord AS \"order\", car_no AS carNo, player_code AS playerCode, player_name AS playerName,
                race_time AS raceTime, st, accident_name AS accidentName, foul_code AS foulCode
           FROM race_results
          WHERE place_code = ?1 AND race_date = ?2 AND race_no = ?3
            AND car_no > 0 AND player_code <> '' AND player_name <> ''
          ORDER BY ord",
        of(race),
    )?;
    let mut refunds = Map::new();
    let paid = objects(
        old,
        "SELECT bet_type, combo, finish_order AS \"order\", refund, popularity AS pop, votes AS refundVotes,
                type_code AS typeCode, type_name AS typeName
           FROM race_refunds
          WHERE place_code = ?1 AND race_date = ?2 AND race_no = ?3 AND bet_type <> 'absent'
          ORDER BY bet_type, seq",
        of(race),
    )?;
    for mut item in paid {
        let Some(Value::String(bet)) = item.remove("bet_type") else { continue };
        let combo = item.remove("combo");
        let cars: Vec<&str> = combo.as_ref().and_then(Value::as_str).unwrap_or("").split('-').collect();
        for (i, car) in cars.iter().enumerate() {
            let key = if cars.len() == 1 { "carNo".to_owned() } else { format!("{}thCarNo", i + 1) };
            item.insert(key, (*car).into());
        }
        let (code, name) = (item.remove("typeCode"), item.remove("typeName"));
        let group =
            refunds.entry(bet).or_insert_with(|| json!({"typeCode": code, "typeName": name, "list": []}));
        if let Some(list) = group["list"].as_array_mut() {
            list.push(item.into());
        }
    }
    Ok(Some(json!({"raceResult": rows, "refundInfo": refunds})))
}

fn odds(old: &Connection, race: &RaceKey) -> Result<Option<Value>, StoreError> {
    let mut body = json!({});
    let rows = objects(
        old,
        "SELECT bet_type, combo, odds FROM race_odds WHERE place_code = ?1 AND race_date = ?2 AND race_no = ?3",
        of(race),
    )?;
    for row in &rows {
        let text = |key: &str| row.get(key).and_then(Value::as_str);
        let (Some(bet), Some(combo), Some(price)) = (text("bet_type"), text("combo"), text("odds")) else {
            continue;
        };
        let Some(bet) = BetType::ALL.into_iter().find(|b| b.code() == bet) else { continue };
        let (cars, range) = match bet {
            BetType::Win => (1, false),
            BetType::Place => (1, true),
            BetType::Exacta | BetType::Quinella => (2, false),
            BetType::Wide => (2, true),
            BetType::Trifecta | BetType::Trio => (3, false),
        };
        let path: Vec<&str> = combo.split('-').collect();
        if path.len() != cars {
            continue;
        }
        let leaf = if range {
            let Some((min, max)) = price.split_once('-') else { continue };
            // 旧アプリは、欠車を含む組の null を 0 にしていた。票がない組は 0.0 なので見分けられる
            if (min, max) == ("0", "0") {
                continue;
            }
            json!({"min": min, "max": max})
        } else {
            json!(price)
        };
        let list = &mut body[format!("{}OddsList", bet.code())];
        *path.iter().fold(list, |node, car| &mut node[*car]) = leaf;
    }
    let meta = objects(
        old,
        "SELECT sales_json AS salesInfo, expect_json AS expectInfo, pop_json AS popInfo,
                player_stats_json AS playerList, comment
           FROM race_odds_meta WHERE place_code = ?1 AND race_date = ?2 AND race_no = ?3",
        of(race),
    )?;
    for (key, value) in meta.into_iter().flatten() {
        let value = match value {
            Value::String(s) if key != "comment" => serde_json::from_str(&s).unwrap_or(Value::Null),
            other => other,
        };
        body[key] = value;
    }
    // 票が1つもなければ、オッズとして扱わない
    Ok((!rows.is_empty()).then_some(body))
}
