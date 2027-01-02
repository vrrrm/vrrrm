// 前に見ていた画面へ戻り、また進むための記録
import type { PlayerRef, RaceRef } from "./api";

export type Tab = "today" | "races" | "players" | "search" | "collect" | "settings";

/** 見ている画面と、「開催・レース」と「選手」でそれぞれ選んでいるもの */
export interface View {
  tab: Tab;
  race: RaceRef | null;
  player: PlayerRef | null;
}

/** 見てきた画面を古い順に並べたもの。`at` が、今見ているもの */
export interface Trail {
  views: readonly View[];
  at: number;
}

export const START: Trail = { views: [{ tab: "today", race: null, player: null }], at: 0 };

export const viewOf = ({ views, at }: Trail): View => views[at]!;

/** 同じ日のレースからレースへ移っただけか。← → で何レースも見た後でも、1度で前の画面に戻れるようにする */
function turnsPage(from: View, to: View): boolean {
  if (from.tab !== "races" || to.tab !== "races") return false;
  const [a, b] = [from.race, to.race];
  return a?.raceNo !== undefined && b?.raceNo !== undefined && a.place === b.place && a.date === b.date;
}

/** 画面を移る。戻った後なら、進む先は消える。今と同じ画面なら、何も変えない */
export function go(trail: Trail, change: Partial<View>): Trail {
  const now = viewOf(trail);
  const next = { ...now, ...change };
  if (JSON.stringify(next) === JSON.stringify(now)) return trail;
  const before = trail.views.slice(0, turnsPage(now, next) ? trail.at : trail.at + 1);
  return { views: [...before, next], at: before.length };
}

/** 戻る(`-1`)か、進む(`1`)。先がなければ、何も変えない */
export function step(trail: Trail, by: -1 | 1): Trail {
  const at = trail.at + by;
  return trail.views[at] ? { ...trail, at } : trail;
}
