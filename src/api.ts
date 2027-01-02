import { Channel, invoke } from "@tauri-apps/api/core";
import type { AppInfo, CollectorStatus, Licenses, Overview, SavedData, SavedFile, Settings } from "./generated/app";
import type {
  AlertView,
  BackupState,
  CollectPlan,
  Comparison,
  DayDetail,
  DayMonth,
  DayRow,
  Imported,
  MeetingDetail,
  MemoPage,
  OddsGaps,
  OddsHistory,
  PlayerDetail,
  PlayerFilter,
  PlayerPage,
  RaceDetail,
  RacePage,
  RestorePlan,
  RunFilter,
  SearchChoices,
  SearchPage,
  SearchQuery,
  TextSize,
  TodayView,
} from "./generated/store";

export type * from "./generated/app";
export type * from "./generated/store";

/** 1レース。`raceNo` がなければ、その日の一覧。`meeting` が真なら、その日を含む節のまとめ */
export interface RaceRef {
  place: number;
  date: string;
  raceNo?: number;
  meeting?: boolean;
}

/** 1人の選手。`rival` があれば、その選手と比べる */
export interface PlayerRef {
  code: string;
  rival?: string;
}

export const api = {
  // 保存したデータを読む。サイトには何も送らない
  overview: () => invoke<Overview>("overview"),
  today: () => invoke<TodayView>("today"),
  dayMonths: (place: number | null) => invoke<DayMonth[]>("day_months", { place }),
  days: (place: number | null, month: string) => invoke<DayRow[]>("days", { place, month }),
  /** オッズの足りない日。どこまで前から並べるかは `setGapDays` で決める */
  oddsGaps: (place: number | null) => invoke<OddsGaps>("odds_gaps", { place }),
  /** 集めたレースの中に、結果の足りないものがある日。`oddsGaps` にある日は除く */
  resultGaps: (place: number | null) => invoke<DayRow[]>("result_gaps", { place }),
  day: (place: number, date: string) => invoke<DayDetail | null>("day", { place, date }),
  /** この日を含む節の、選手ごとの着順 */
  meeting: (place: number, date: string) => invoke<MeetingDetail | null>("meeting", { place, date }),
  race: (place: number, date: string, raceNo: number) =>
    invoke<RaceDetail | null>("race", { place, date, raceNo }),
  oddsHistory: (place: number, date: string, raceNo: number, bet: string) =>
    invoke<OddsHistory>("odds_history", { place, date, raceNo, bet }),
  players: (filter: PlayerFilter) => invoke<PlayerPage>("players", { filter }),
  /** `all` が偽なら、戦績は新しいほうの一部だけを返す。成績は、いつもすべての走で数える */
  player: (code: string, filter: RunFilter, all: boolean) =>
    invoke<PlayerDetail | null>("player", { code, filter, all }),
  compare: (codes: [string, string], filter: RunFilter) =>
    invoke<Comparison | null>("compare", { codes, filter }),
  searchChoices: () => invoke<SearchChoices>("search_choices"),
  search: (query: SearchQuery) => invoke<SearchPage>("search", { query }),
  /** 同じ条件に合う走のあるレースを、1レース1行で返す */
  searchRaces: (query: SearchQuery) => invoke<RacePage>("search_races", { query }),
  /** 普段のブラウザで、公式サイトの結果のページを開く。アプリからは何も送らない */
  openResultPage: (place: number, date: string, raceNo: number) =>
    invoke<void>("open_result_page", { place, date, raceNo }),
  setMemo: (place: number, date: string, raceNo: number, memo: string) =>
    invoke<void>("set_memo", { place, date, raceNo, memo }),
  setPlayerMemo: (code: string, memo: string) => invoke<void>("set_player_memo", { code, memo }),
  memos: (words: string) => invoke<MemoPage>("memos", { words }),
  setFavorite: (code: string, on: boolean) => invoke<void>("set_favorite", { code, on }),

  // 締切前の知らせ。保存した時刻だけを見て、サイトには何も送らない
  alerts: () => invoke<AlertView>("alerts"),
  addAlert: (place: number, date: string, raceNo: number) => invoke<void>("add_alert", { place, date, raceNo }),
  removeAlert: (place: number, date: string, raceNo: number) => invoke<void>("remove_alert", { place, date, raceNo }),
  setAlertMinutes: (minutes: number) => invoke<void>("set_alert_minutes", { minutes }),
  tryAlert: () => invoke<void>("try_alert"),

  // メモとお気に入りの控え。場所を選ばずに閉じたら null
  exportUserData: () => invoke<SavedFile | null>("export_user_data"),
  importUserData: () => invoke<Imported | null>("import_user_data"),

  // 集めたデータも入った、まるごとの控え。場所を選ばずに閉じたら null
  saveData: () => invoke<SavedData | null>("save_data"),
  backupState: () => invoke<BackupState>("backup_state"),
  putOffBackup: () => invoke<void>("put_off_backup"),
  planRestore: () => invoke<RestorePlan | null>("plan_restore"),
  /** `planRestore` で確かめた控えに入れ替える。返すのは、それまでのデータを残した場所 */
  restore: () => invoke<string>("restore"),
  cancelRestore: () => invoke<void>("cancel_restore"),

  // 収集
  collectorStatus: () => invoke<CollectorStatus>("collector_status"),
  collectToday: () => invoke<void>("collect_today"),
  /** `place` が `null` なら全場 */
  collectRecent: (place: number | null) => invoke<void>("collect_recent", { place }),
  /** 期間を集めると何件送るかを数える。まだ送らない。`place` が `null` なら全場 */
  planRange: (place: number | null, from: string, to: string) => invoke<CollectPlan>("plan_range", { place, from, to }),
  collectRange: (place: number | null, from: string, to: string) => invoke<void>("collect_range", { place, from, to }),
  /** `oddsGaps` の日を、古い日から `days` 日分だけ集める */
  collectGaps: (place: number | null, days: number) => invoke<void>("collect_gaps", { place, days }),
  /** 選手の戦績のうち、まだ集めていないレースを、新しいほうから `races` レース分だけ集める */
  collectPlayer: (code: string, filter: RunFilter, races: number) =>
    invoke<void>("collect_player", { code, filter, races }),
  pause: () => invoke<void>("collector_pause"),
  resume: () => invoke<void>("collector_resume"),
  clear: () => invoke<void>("collector_clear"),

  settings: () => invoke<Settings>("settings"),
  setKeepPredictions: (on: boolean) => invoke<void>("set_keep_predictions", { on }),
  /** `null` なら、見つかった日をすべて並べる */
  setGapDays: (within: number | null) => invoke<void>("set_gap_days", { within }),
  /** 足りない日の並びを、開いておくか畳んでおくか */
  setGapsOpen: (open: boolean) => invoke<void>("set_gaps_open", { open }),
  textSize: () => invoke<TextSize>("text_size"),
  /** `TextSize` の `choices` にある % */
  setTextSize: (percent: number) => invoke<void>("set_text_size", { percent }),
  setCheckUpdates: (on: boolean) => invoke<void>("set_check_updates", { on }),

  licenses: () => invoke<Licenses>("licenses"),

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
