//! 1レースを1行で見る形。1日の結果と、検索の結果に使う。

use super::race::PayoutRow;
use crate::policy::PARTIAL_RESULT;
use crate::{Store, StoreError};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct RaceLine {
    pub place: i64,
    pub date: String,
    pub race_no: i64,
    pub race_name: Option<String>,
    pub start_time: Option<String>,
    pub has_result: bool,
    /// 結果がまだ途中か
    pub partial: bool,
    /// 不成立か。中止を含む。着順も払戻もない
    pub voided: bool,
    /// 3着まで。同着があるので、3台とは限らない
    pub top: Vec<TopRider>,
    /// 頼まれた賭式と額に合う払戻だけ
    pub payouts: Vec<PayoutRow>,
    pub has_memo: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct TopRider {
    pub finish_order: i64,
    pub car_no: i64,
    pub player_code: String,
    pub player_name: String,
    /// 単勝の人気。払戻にあるので、勝った車だけ
    pub popularity: Option<i64>,
}

impl Store {
    /// `ids` の並びのまま返す。払戻は、`bet` の賭式の、`min` 円以上のものだけを付ける
    pub(super) fn race_lines(
        &self,
        ids: &[i64],
        bet: Option<&str>,
        min: Option<i64>,
    ) -> Result<Vec<RaceLine>, StoreError> {
        let mut race = self.conn.prepare_cached(&format!(
            "SELECT r.place_code, r.race_date, r.race_no, r.race_name, r.start_time,
                    EXISTS (SELECT 1 FROM results x WHERE x.race_id = r.race_id), {PARTIAL_RESULT},
                    EXISTS (SELECT 1 FROM user_race_memos n WHERE n.race_id = r.race_id), voided
               FROM races r WHERE r.race_id = ?1"
        ))?;
        let mut top = self.conn.prepare_cached(
            "SELECT x.finish_order, x.car_no, x.player_code, p.name,
                    (SELECT y.popularity FROM payouts y
                      WHERE y.race_id = x.race_id AND y.bet_type = 'tns' AND y.combo = CAST(x.car_no AS TEXT))
               FROM results x JOIN players p USING (player_code)
              WHERE x.race_id = ?1 AND x.finish_order <= 3 ORDER BY x.finish_order, x.car_no",
        )?;
        ids.iter()
            .map(|id| {
                let mut line = race.query_row([id], |r| {
                    Ok(RaceLine {
                        place: r.get(0)?,
                        date: r.get(1)?,
                        race_no: r.get(2)?,
                        race_name: r.get(3)?,
                        start_time: r.get(4)?,
                        has_result: r.get(5)?,
                        partial: r.get(6)?,
                        has_memo: r.get(7)?,
                        voided: r.get(8)?,
                        top: Vec::new(),
                        payouts: Vec::new(),
                    })
                })?;
                line.top = top
                    .query_map([id], |r| {
                        Ok(TopRider {
                            finish_order: r.get(0)?,
                            car_no: r.get(1)?,
                            player_code: r.get(2)?,
                            player_name: r.get(3)?,
                            popularity: r.get(4)?,
                        })
                    })?
                    .collect::<Result<_, _>>()?;
                if !line.voided {
                    line.payouts = self.payouts(*id, bet, min)?;
                }
                Ok(line)
            })
            .collect()
    }
}
