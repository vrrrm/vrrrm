use super::player::{HistoryRow, PaceStats, PlayerRow, PlayerStats, RunFilter, TrackStats};
use crate::{Store, StoreError};
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::{BTreeSet, HashMap};

/// 比べる2人のうちの1人。どの数も、同じ条件で絞った走から数える
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Compared {
    pub player: PlayerRow,
    pub stats: PlayerStats,
    pub by_track: Vec<TrackStats>,
    pub pace: Vec<PaceStats>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export, export_to = "store.ts"))]
#[serde(rename_all = "camelCase")]
pub struct Comparison {
    pub sides: [Compared; 2],
    /// 2人とも走り、どちらの走も条件に合う、同じレース。新しい順。欠車と不成立は入れない
    pub met: Vec<[HistoryRow; 2]>,
    /// `met` のうち、2人とも完走し、それぞれが先着した回数
    pub ahead: [i64; 2],
    pub tied: i64,
    /// 条件を付けないときの、2人のハンデ
    pub handicaps: Vec<i64>,
}

impl Store {
    /// 2人を同じ条件で比べる。どちらかの選手がいなければ `None`
    pub fn compare(&self, codes: [&str; 2], filter: &RunFilter) -> Result<Option<Comparison>, StoreError> {
        let [a, b] = codes;
        let (Some(first), Some(second)) = (self.compared(a, filter)?, self.compared(b, filter)?) else {
            return Ok(None);
        };
        let race = |r: &HistoryRow| (r.date.clone(), r.place, r.race_no);
        let mut theirs: HashMap<_, _> = self
            .history(b, filter, None)?
            .rows
            .into_iter()
            .filter(|r| r.counted)
            .map(|r| (race(&r), r))
            .collect();
        let mine = self.history(a, filter, None)?.rows.into_iter().filter(|r| r.counted);
        let met: Vec<_> = mine.filter_map(|r| theirs.remove(&race(&r)).map(|other| [r, other])).collect();

        // 事故や不成立では、どちらが速かったか分からない
        let (mut ahead, mut tied) = ([0, 0], 0);
        for [a, b] in &met {
            let (Some(a), Some(b)) = (a.finish_order, b.finish_order) else { continue };
            match a.cmp(&b) {
                Ordering::Less => ahead[0] += 1,
                Ordering::Greater => ahead[1] += 1,
                Ordering::Equal => tied += 1,
            }
        }
        let handicaps: BTreeSet<i64> = self.handicaps(a)?.into_iter().chain(self.handicaps(b)?).collect();
        Ok(Some(Comparison {
            sides: [first, second],
            met,
            ahead,
            tied,
            handicaps: handicaps.into_iter().collect(),
        }))
    }

    fn compared(&self, code: &str, filter: &RunFilter) -> Result<Option<Compared>, StoreError> {
        let Some(player) = self.player_row(code)? else { return Ok(None) };
        Ok(Some(Compared {
            player,
            stats: self.player_stats(code, filter)?,
            by_track: self.track_stats(code, filter)?,
            pace: self.pace_stats(code, filter)?,
        }))
    }
}
