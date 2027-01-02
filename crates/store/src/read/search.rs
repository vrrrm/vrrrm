use super::line::RaceLine;
use super::race::RETRIAL;
use super::{PLAYER_MATCH, cut, like_patterns};
use crate::{Store, StoreError};
use parse::BetType;
use rusqlite::{Row, named_params, types::FromSql};
use serde::{Deserialize, Serialize};

/// 一度に出す件数。これより多ければ、条件を絞ってもらう
const LIMIT: usize = 1000;

/// 着のほかにあったこと。1つの走に、いくつもあることがある
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub enum Trouble {
    /// 「落車」「自落」「他落」など
    Fall,
    /// 落車と欠車のほかの、事故と失格
    Accident,
    /// 「欠車」と「欠責」
    Absent,
    Flying,
    /// フライングのほかの、スタートの反則と戒告
    StartFoul,
    Warned,
    Retrial,
}

/// 落車した側の名前。「落因」「落妨」は、名前からは落車させた側なので入れない
const FELL: &str = "(x.accident_name = '落車' OR x.accident_name LIKE '%落')";

impl Trouble {
    fn condition(self) -> String {
        match self {
            Self::Fall => FELL.to_owned(),
            Self::Accident => format!("NOT {FELL} AND x.accident_name NOT LIKE '欠%'"),
            Self::Absent => "x.accident_name LIKE '欠%'".to_owned(),
            Self::Flying => "x.foul_code = 'F'".to_owned(),
            Self::StartFoul => "x.foul_code <> 'F'".to_owned(),
            Self::Warned => "x.warned".to_owned(),
            Self::Retrial => RETRIAL.to_owned(),
        }
    }
}

/// 空の項目は条件にしない
#[derive(Debug, Clone, Default, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts", optional_fields))]
#[serde(rename_all = "camelCase", default)]
pub struct SearchQuery {
    pub player: Option<String>,
    pub place: Option<i64>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub order_min: Option<i64>,
    pub order_max: Option<i64>,
    /// `min_refund` を見る賭式。なければどの賭式でもよい
    pub bet_type: Option<String>,
    pub min_refund: Option<i64>,
    /// お気に入りの選手だけ
    pub favorites: bool,
    /// レースのメモがあるものだけ
    pub memo: bool,
    pub distance: Option<i64>,
    /// ナイターの名前(「ミッドナイト」など)
    pub nighter: Option<String>,
    /// 空白で区切った言葉が、すべて入ったレース名
    pub race_name: Option<String>,
    pub car_no: Option<i64>,
    pub handicap: Option<i64>,
    /// 発走したときの走路状態のコード
    pub track: Option<i64>,
    pub grade: Option<String>,
    pub trouble: Option<Trouble>,
}

/// 集めたレースにある値。条件の選択肢にする
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SearchChoices {
    pub distances: Vec<i64>,
    pub handicaps: Vec<i64>,
    pub grades: Vec<String>,
    pub nighters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SearchRow {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub title: Option<String>,
    pub race_name: Option<String>,
    pub finish_order: Option<i64>,
    pub accident_name: Option<String>,
    /// レースが不成立か。中止を含む
    pub voided: bool,
    pub car_no: i64,
    pub player_code: String,
    pub player_name: String,
    pub race_ms: Option<i64>,
    pub st_ms: Option<i64>,
    pub foul_code: Option<String>,
    pub warned: bool,
    pub retrial: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub rows: Vec<SearchRow>,
    pub has_more: bool,
}

/// 条件に合う走のあるレース
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RacePage {
    pub rows: Vec<RaceLine>,
    pub has_more: bool,
}

const DAY_JOINS: &str = "LEFT JOIN race_days d ON d.place_code = r.place_code AND d.race_date = r.race_date
               LEFT JOIN meetings m USING (meeting_id)";

impl Store {
    pub fn search_choices(&self) -> Result<SearchChoices, StoreError> {
        Ok(SearchChoices {
            distances: self.distinct("distance_m", "races")?,
            handicaps: self.distinct("handicap_m", "entries")?,
            grades: self.distinct("m.grade_name", &format!("races r {DAY_JOINS}"))?,
            nighters: self.distinct("m.nighter_name", &format!("races r {DAY_JOINS}"))?,
        })
    }

    fn distinct<T: FromSql>(&self, column: &str, from: &str) -> Result<Vec<T>, StoreError> {
        let sql = format!("SELECT DISTINCT {column} FROM {from} WHERE {column} IS NOT NULL ORDER BY 1");
        let mut stmt = self.conn.prepare_cached(&sql)?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// 収集した結果から探す。1行が、1人の1走
    pub fn search(&self, q: &SearchQuery) -> Result<SearchPage, StoreError> {
        let columns = format!(
            "r.place_code, r.race_date, r.race_no, COALESCE(m.title, m.grade_name), x.finish_order,
                    x.accident_name, x.car_no, x.player_code, p.name, x.race_ms, x.st_ms, r.race_name,
                    x.foul_code, x.warned, {RETRIAL}, r.voided"
        );
        let order = "ORDER BY r.race_date DESC, r.place_code, r.race_no,
                       x.finish_order IS NULL, x.finish_order, x.car_no";
        let (rows, has_more) = self.matching(q, &columns, order, |r| {
            Ok(SearchRow {
                place: r.get(0)?,
                date: r.get(1)?,
                race_no: r.get(2)?,
                title: r.get(3)?,
                race_name: r.get(11)?,
                finish_order: r.get(4)?,
                accident_name: r.get(5)?,
                car_no: r.get(6)?,
                player_code: r.get(7)?,
                player_name: r.get(8)?,
                race_ms: r.get(9)?,
                st_ms: r.get(10)?,
                foul_code: r.get(12)?,
                warned: r.get(13)?,
                retrial: r.get(14)?,
                voided: r.get(15)?,
            })
        })?;
        Ok(SearchPage { rows, has_more })
    }

    /// 同じ条件に合う走のあるレースを、1レース1行で返す
    pub fn search_races(&self, q: &SearchQuery) -> Result<RacePage, StoreError> {
        let order = "GROUP BY r.race_id ORDER BY r.race_date DESC, r.place_code, r.race_no";
        let (ids, has_more) = self.matching(q, "r.race_id", order, |r| r.get(0))?;
        // 払戻で探したら、当たった払戻を出す。探していなければ、賭式を選ぶまでは3連単を出す
        let bet = q.bet_type.as_deref().filter(|b| !b.is_empty());
        let bet = bet.or_else(|| q.min_refund.is_none().then_some(BetType::Trifecta.code()));
        Ok(RacePage { rows: self.race_lines(&ids, bet, q.min_refund)?, has_more })
    }

    /// 条件に合う走から `columns` を読む。多すぎるときは途中までにする
    fn matching<T>(
        &self,
        q: &SearchQuery,
        columns: &str,
        order: &str,
        read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<(Vec<T>, bool), StoreError> {
        let (like, kana) = like_patterns(q.player.as_deref().unwrap_or_default());
        let text = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
        let trouble = q.trouble.map_or_else(|| "TRUE".to_owned(), Trouble::condition);
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {columns}
               FROM races r
               JOIN results x USING (race_id)
               JOIN players p USING (player_code)
               LEFT JOIN entries e ON e.race_id = x.race_id AND e.car_no = x.car_no
               {DAY_JOINS}
              WHERE (:like = '%%' OR x.player_code IN (SELECT player_code FROM players WHERE {PLAYER_MATCH}))
                AND (:place IS NULL OR r.place_code = :place)
                AND (:from IS NULL OR r.race_date >= :from)
                AND (:to IS NULL OR r.race_date <= :to)
                AND (:order_min IS NULL OR x.finish_order >= :order_min)
                AND (:order_max IS NULL OR x.finish_order <= :order_max)
                AND (:refund IS NULL OR EXISTS (
                        SELECT 1 FROM payouts y WHERE y.race_id = r.race_id AND y.refund_yen >= :refund
                           AND (:bet IS NULL OR y.bet_type = :bet)))
                AND (NOT :favorites OR x.player_code IN (SELECT player_code FROM user_favorites))
                AND (NOT :memo OR r.race_id IN (SELECT race_id FROM user_race_memos))
                AND (:distance IS NULL OR r.distance_m = :distance)
                AND (:nighter IS NULL OR m.nighter_name = :nighter)
                AND (:race_name IS NULL OR has_words(r.race_name, :race_name))
                AND (:car_no IS NULL OR x.car_no = :car_no)
                AND (:handicap IS NULL OR e.handicap_m = :handicap)
                -- 発走時点の天候がまだなら、走路状態の 0 は「良」ではなく未発表かもしれない
                AND (:track IS NULL OR r.race_situation = :track AND r.race_weather IS NOT NULL)
                AND (:grade IS NULL OR m.grade_name = :grade)
                AND ({trouble})
              {order} LIMIT :limit"
        ))?;
        let params = named_params! {
            ":like": like, ":kana": kana, ":place": q.place, ":from": text(&q.from), ":to": text(&q.to),
            ":order_min": q.order_min, ":order_max": q.order_max,
            ":refund": q.min_refund, ":bet": text(&q.bet_type), ":limit": LIMIT as i64 + 1,
            ":favorites": q.favorites, ":memo": q.memo, ":distance": q.distance,
            ":nighter": text(&q.nighter), ":race_name": text(&q.race_name),
            ":car_no": q.car_no, ":handicap": q.handicap, ":track": q.track, ":grade": text(&q.grade),
        };
        let rows = stmt.query_map(params, read)?.collect::<Result<_, _>>()?;
        Ok(cut(rows, LIMIT))
    }
}
