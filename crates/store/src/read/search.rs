use super::{PLAYER_MATCH, cut, like_patterns};
use crate::{Store, StoreError};
use rusqlite::named_params;
use serde::{Deserialize, Serialize};

/// 一度に出す件数。これより多ければ、条件を絞ってもらう
const LIMIT: usize = 1000;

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
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SearchRow {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub title: Option<String>,
    pub finish_order: Option<i64>,
    pub accident_name: Option<String>,
    pub car_no: i64,
    pub player_code: String,
    pub player_name: String,
    pub race_ms: Option<i64>,
    pub st_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct SearchPage {
    pub rows: Vec<SearchRow>,
    pub has_more: bool,
}

impl Store {
    /// 収集した結果から探す。1行が、1人の1走
    pub fn search(&self, q: &SearchQuery) -> Result<SearchPage, StoreError> {
        let (like, kana) = like_patterns(q.player.as_deref().unwrap_or_default());
        let text = |s: &Option<String>| s.clone().filter(|s| !s.is_empty());
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT r.place_code, r.race_date, r.race_no, COALESCE(m.title, m.grade_name), x.finish_order,
                    x.accident_name, x.car_no, x.player_code, p.name, x.race_ms, x.st_ms
               FROM races r
               JOIN results x USING (race_id)
               JOIN players p USING (player_code)
               LEFT JOIN race_days d ON d.place_code = r.place_code AND d.race_date = r.race_date
               LEFT JOIN meetings m USING (meeting_id)
              WHERE (:like = '%%' OR x.player_code IN (SELECT player_code FROM players WHERE {PLAYER_MATCH}))
                AND (:place IS NULL OR r.place_code = :place)
                AND (:from IS NULL OR r.race_date >= :from)
                AND (:to IS NULL OR r.race_date <= :to)
                AND (:order_min IS NULL OR x.finish_order >= :order_min)
                AND (:order_max IS NULL OR x.finish_order <= :order_max)
                AND (:refund IS NULL OR EXISTS (
                        SELECT 1 FROM payouts y WHERE y.race_id = r.race_id AND y.refund_yen >= :refund
                           AND (:bet IS NULL OR y.bet_type = :bet)))
              ORDER BY r.race_date DESC, r.place_code, r.race_no,
                       x.finish_order IS NULL, x.finish_order, x.car_no
              LIMIT :limit"
        ))?;
        let params = named_params! {
            ":like": like, ":kana": kana, ":place": q.place, ":from": text(&q.from), ":to": text(&q.to),
            ":order_min": q.order_min, ":order_max": q.order_max,
            ":refund": q.min_refund, ":bet": text(&q.bet_type), ":limit": LIMIT as i64 + 1,
        };
        let rows = stmt
            .query_map(params, |r| {
                Ok(SearchRow {
                    place: r.get(0)?,
                    date: r.get(1)?,
                    race_no: r.get(2)?,
                    title: r.get(3)?,
                    finish_order: r.get(4)?,
                    accident_name: r.get(5)?,
                    car_no: r.get(6)?,
                    player_code: r.get(7)?,
                    player_name: r.get(8)?,
                    race_ms: r.get(9)?,
                    st_ms: r.get(10)?,
                })
            })?
            .collect::<Result<_, _>>()?;
        let (rows, has_more) = cut(rows, LIMIT);
        Ok(SearchPage { rows, has_more })
    }
}
