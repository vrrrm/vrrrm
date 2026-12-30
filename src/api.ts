import { Channel, invoke } from "@tauri-apps/api/core";
import type { AppInfo, CollectorStatus, Overview } from "./generated/app";
import type {
  DayDetail,
  DayPage,
  Imported,
  LegacySummary,
  PlayerDetail,
  PlayerPage,
  RaceDetail,
  SearchPage,
  SearchQuery,
  TodayView,
} from "./generated/store";

export type * from "./generated/app";
export type * from "./generated/store";

/** 1レース。`raceNo` がなければ、その日の最初のレース */
export interface RaceRef {
  place: number;
  date: string;
  raceNo?: number;
}

export const api = {
  // 保存したデータを読む。サイトには何も送らない
  overview: () => invoke<Overview>("overview"),
  today: () => invoke<TodayView>("today"),
  days: (place: number | null, limit: number) => invoke<DayPage>("days", { place, limit }),
  day: (place: number, date: string) => invoke<DayDetail | null>("day", { place, date }),
  race: (place: number, date: string, raceNo: number) =>
    invoke<RaceDetail | null>("race", { place, date, raceNo }),
  players: (query: string, favorites: boolean) => invoke<PlayerPage>("players", { query, favorites }),
  player: (code: string) => invoke<PlayerDetail | null>("player", { code }),
  search: (query: SearchQuery) => invoke<SearchPage>("search", { query }),
  setMemo: (place: number, date: string, raceNo: number, memo: string) =>
    invoke<void>("set_memo", { place, date, raceNo, memo }),
  setFavorite: (code: string, on: boolean) => invoke<void>("set_favorite", { code, on }),

  // 収集
  collectorStatus: () => invoke<CollectorStatus>("collector_status"),
  collectToday: () => invoke<void>("collect_today"),
  /** `place` が `null` なら全場 */
  collectRecent: (place: number | null) => invoke<void>("collect_recent", { place }),
  collectRange: (place: number, from: string, to: string) => invoke<void>("collect_range", { place, from, to }),
  pause: () => invoke<void>("collector_pause"),
  resume: () => invoke<void>("collector_resume"),
  clear: () => invoke<void>("collector_clear"),

  // 旧アプリのデータ。旧アプリの DB は読むだけで、サイトにも送らない
  legacyPath: () => invoke<string>("legacy_path"),
  legacySummary: (path: string) => invoke<LegacySummary>("legacy_summary", { path }),
  legacyImport: (path: string, withRaces: boolean) => invoke<Imported>("legacy_import", { path, withRaces }),

  // アプリの更新。オートレースのサイトではなく、アプリの配信元につなぐ
  appInfo: () => invoke<AppInfo>("app_info"),
  updateCheck: () => invoke<string | null>("update_check"),
  /** 成功するとアプリが終わり、新しい版が開く */
  updateInstall: (onProgress: (percent: number) => void) =>
    invoke<void>("update_install", { progress: new Channel(onProgress) }),

  // 画面のボタンで、すぐに取り直す
  fetchToday: () => invoke<void>("fetch_today"),
  fetchRecent: (place: number) => invoke<void>("fetch_recent", { place }),
  fetchOdds: (place: number, date: string, raceNo: number) => invoke<void>("fetch_odds", { place, date, raceNo }),
  fetchRace: (place: number, date: string, raceNo: number) => invoke<void>("fetch_race", { place, date, raceNo }),
  fetchPlayers: () => invoke<void>("fetch_players"),
  fetchProfile: (code: string) => invoke<void>("fetch_profile", { code }),
};
