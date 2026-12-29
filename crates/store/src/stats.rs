use crate::{Store, StoreError};

/// 収集した結果と、出走表に付いてきた過去成績を合わせた集計
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlayerStats {
    pub runs: i64,
    pub first: i64,
    pub top2: i64,
    pub top3: i64,
    pub accidents: i64,
    pub avg_race_ms: Option<f64>,
    pub avg_st_ms: Option<f64>,
}

impl Store {
    pub fn player_stats(&self, player_code: &str) -> Result<PlayerStats, StoreError> {
        Ok(self.conn.query_row(
            "SELECT COUNT(*),
                    COUNT(*) FILTER (WHERE finish_order = 1),
                    COUNT(*) FILTER (WHERE finish_order <= 2),
                    COUNT(*) FILTER (WHERE finish_order <= 3),
                    COUNT(*) FILTER (WHERE accident_name IS NOT NULL),
                    AVG(race_ms), AVG(st_ms)
               FROM player_runs WHERE player_code = ?1",
            [player_code],
            |r| {
                Ok(PlayerStats {
                    runs: r.get(0)?,
                    first: r.get(1)?,
                    top2: r.get(2)?,
                    top3: r.get(3)?,
                    accidents: r.get(4)?,
                    avg_race_ms: r.get(5)?,
                    avg_st_ms: r.get(6)?,
                })
            },
        )?)
    }
}
