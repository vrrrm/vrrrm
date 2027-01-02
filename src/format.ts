import type { DayRow, HistoryRow, Imported, PayoutRow, ResultView } from "./api";

export const PLACES: readonly (readonly [number, string])[] = [
  [2, "川口"],
  [3, "伊勢崎"],
  [4, "浜松"],
  [5, "飯塚"],
  [6, "山陽"],
];

export const BETS: readonly (readonly [string, string])[] = [
  ["tns", "単勝"],
  ["fns", "複勝"],
  ["rtw", "2連単"],
  ["rfw", "2連複"],
  ["rt3", "3連単"],
  ["rf3", "3連複"],
  ["wid", "ワイド"],
];

const KINDS: Record<string, string> = { info: "レース情報", program: "出走表", result: "結果", odds: "オッズ" };
export const TRACKS: Record<number, string> = { 0: "良", 1: "湿", 2: "風", 3: "油", 4: "荒", 5: "斑" };
/** スタートの反則。名前は、公式の結果のページの凡例にあるもの */
const FOULS: Record<string, string> = {
  F: "フライング",
  L: "出残り",
  A: "その他異常発走",
  B: "後方スタート",
  W: "スタート戒告",
};
const WEEK = "日月火水木金土";

export const placeName = (code: number | null) =>
  code === null ? "" : (PLACES.find(([c]) => c === code)?.[1] ?? `場${code}`);

export const betName = (code: string) => BETS.find(([c]) => c === code)?.[1] ?? code;

/** "架空　　一郎" のように空白の数がまちまちなので、1つにそろえる */
export const personName = (name: string) => name.trim().replace(/\s+/g, " ");

/** 公式の応答には「浜　松」のように、字の間を空けた場の名前がある */
export const tightName = (name: string) => name.replace(/\s+/g, "");

/**
 * 開催名から、場と日付で分かる部分を除いて短くする。
 * "令和８年度架空市営　普通開催　１２／２４～" を "普通開催" にする
 */
export function meetingName(title: string): string {
  const narrow = title.replace(/[０-９Ａ-Ｚａ-ｚ]/g, (c) => String.fromCharCode(c.charCodeAt(0) - 0xfee0));
  const short = narrow
    .replace(/^令和(\d+|元)年度(\S*市営\s+)?/, "")
    .replace(/\s+\d+[／/]\d+[～〜~]$/, "")
    .trim();
  return short || title;
}

/** 1/1000 秒の整数を秒にする。走破タイムは3桁、試走と ST は2桁 */
export const seconds = (ms: number | null, digits: 2 | 3) => (ms === null ? "" : (ms / 1000).toFixed(digits));

/** 上げ下げの分かる数。"+1.5" "-0.3" */
export function signed(value: number | null): string {
  if (value === null) return "-";
  const text = value.toFixed(1);
  if (Number(text) === 0) return "0.0";
  return value > 0 ? `+${text}` : text;
}

/** 入力欄の文字。空欄は条件にしない */
export const numberOf = (text: string) => (text === "" ? undefined : Number(text));

export const rate = (count: number, total: number) =>
  total > 0 ? `${((count / total) * 100).toFixed(1)}%` : "-";

/** 公式の応答にある率。数え直さず、そのまま出す */
export const percent = (value: number | null) => (value === null ? "" : `${value.toFixed(1)}%`);

/** 1着、2着、3着、着外の数を "1-2-2-5" にする */
export const orderCounts = (counts: readonly number[]) => counts.join("-");

/** "2026-12-26" を "12/26(土)" にする */
export function dayLabel(date: string, withYear = false): string {
  const [y = 0, m = 1, d = 1] = date.split("-").map(Number);
  const label = `${m}/${d}(${WEEK[new Date(y, m - 1, d).getDay()]})`;
  return withYear ? `${y}/${label}` : label;
}

/** "2026-12" を "2026年12月" にする */
export function monthLabel(month: string): string {
  const [y, m] = month.split("-").map(Number);
  return `${y}年${m}月`;
}

/** "2026-12-30T01:31:51" を "12/30 01:31" にする */
export function timeLabel(stamp: string): string {
  const [date = "", time = ""] = stamp.split("T");
  const [, m, d] = date.split("-").map(Number);
  return `${m}/${d} ${time.slice(0, 5)}`;
}

/** ファイルの大きさ。1 MB に満たなければ KB で */
export const sizeLabel = (bytes: number) =>
  bytes < 1e6 ? `${Math.ceil(bytes / 1e3)} KB` : `${(bytes / 1e6).toFixed(1)} MB`;

/** 残りの時間。1時間からは分まで、10分を切ったら秒まで。どちらも "2026-12-31T16:30:05" の形 */
export function remaining(now: string, until: string): string {
  const seconds = Math.max(0, (Date.parse(`${until}Z`) - Date.parse(`${now}Z`)) / 1000);
  const minutes = Math.floor(seconds / 60);
  if (minutes >= 60) return `${Math.floor(minutes / 60)}時間${minutes % 60}分`;
  if (minutes >= 10) return `${minutes}分`;
  return minutes > 0 ? `${minutes}分${seconds % 60}秒` : `${seconds}秒`;
}

/** 公式の表示と同じく、1000 倍以上は小数を出さない */
export const oddsLabel = (odds: number) => (odds >= 1000 ? String(odds) : odds.toFixed(1));

export const oddsRange = (low: number | null, high: number | null) => {
  if (low === null || high === null) return "票なし";
  return low === high ? oddsLabel(low) : `${oddsLabel(low)} - ${oddsLabel(high)}`;
};

/** 着順どおりに当てる賭式だけ矢印でつなぐ */
export const comboLabel = (bet: string, cars: readonly (number | string)[]) =>
  cars.join(bet === "rtw" || bet === "rt3" ? " → " : " - ");

/** グラフの中に置く、短い買い目 */
export const comboMark = (bet: string, cars: readonly number[]) => comboLabel(bet, cars).replaceAll(" ", "");

/** 周回の順位の見出し。最後はゴール線の通過順 */
export const lapLabel = (index: number, count: number) => (index === count - 1 ? "ゴール" : `${index + 1}周目`);

/** 走路状態のコード。意味を確かめられたものだけを出す */
export const trackLabel = (code: number | null) =>
  code === null ? "" : (TRACKS[code] ?? "");

/** その日のレースの数。最終レースが分からなければ、集めた数 */
const raceCount = (d: DayRow) => d.finalRaceNo ?? d.races;

/** 結果は集まったか。もう出てこないと確かめたレースは、待たない */
export const hasAllResults = (d: DayRow) => d.finalRaceNo !== null && d.results + d.noResult >= d.finalRaceNo;

/** オッズの足りないレースの数 */
export const missingOdds = (d: DayRow) => Math.max(0, raceCount(d) - d.odds);

/** この日を集めるのに送る件数の見当。1レースに、レース情報、出走表、結果、オッズの4件。最終レースが分からなければ12レースとみなすので、多めになる */
export function requestCount(d: DayRow): number {
  const races = d.finalRaceNo ?? Math.max(d.races, 12);
  return Math.max(0, (races - d.races) * 2 + (races - d.results - d.noResult) + (races - d.odds));
}

/**
 * 送り終えるまでの時間の見当。1件ずつ、2秒以上空けて送る。
 * まとめて集めた 1,614 件では、応答を待つ分も入れて、1件に平均 2.7 秒かかった
 */
export function sendingTime(count: number): string {
  const [short, long] = [2, 3].map((seconds) => Math.ceil((count * seconds) / 60));
  return short === long ? `約 ${short} 分` : `約 ${short}〜${long} 分`;
}

/** どこまで集めてあるか。結果がそろっていても、オッズが欠けていれば、そのことを出す */
export function progressLabel(d: DayRow): string {
  if (d.races === 0) return "未収集";
  if (!hasAllResults(d)) return `結果 ${d.results}/${d.finalRaceNo ?? "?"}R`;
  return missingOdds(d) > 0 ? `オッズ ${d.odds}/${d.finalRaceNo}R` : `${d.results}R`;
}

/** 払戻の額。特払いや返還など、ふだんと違うときは、その名前も出す */
export function payoutLabel({ refundYen, typeName }: Pick<PayoutRow, "refundYen" | "typeName">): string {
  const yen = refundYen !== null ? `${refundYen.toLocaleString()}円` : "-";
  return typeName && typeName !== "通常" ? `${yen} (${typeName})` : yen;
}

/** 着順の欄。着がなければ、事故や欠車の名前。不成立のレースでは、事故の付いた走も数えないので、そのことを添える */
export function finishLabel(run: Pick<HistoryRow, "finishOrder" | "accidentName" | "voided">): string {
  if (run.finishOrder !== null) return String(run.finishOrder);
  if (!run.voided) return run.accidentName ?? "着なし";
  return run.accidentName ? `${run.accidentName}(不成立)` : "不成立";
}

/** 着のほかに残しておきたいこと。スタートの反則、競走戒告、再試走 */
export const raceNotes = ({ foulCode, warned, retrial }: Pick<ResultView, "foulCode" | "warned" | "retrial">) =>
  [foulCode && (FOULS[foulCode] ?? foulCode), warned && "競走戒告", retrial && "再試走"].filter(Boolean).join("、");

/** 取り込んだ結果。0件のものは書かない */
export function importLabel(d: Imported): string {
  const memos = [
    d.memosAdded && `${d.memosAdded} 件を追加`,
    d.memosUpdated && `${d.memosUpdated} 件を新しい内容に更新`,
    d.memosKept && `${d.memosKept} 件はそのまま`,
  ].filter(Boolean);
  const favorites = [
    d.favoritesAdded && `${d.favoritesAdded} 人を追加`,
    d.favoritesKept && `${d.favoritesKept} 人はそのまま`,
  ].filter(Boolean);
  const list = (label: string, items: unknown[]) => `${label}: ${items.join("、") || "なし"}`;
  return `取り込みました。${list("メモ", memos)} / ${list("お気に入り", favorites)}`;
}

/** 収集の依頼(例: result/3/2026-12-26/1)を読める言葉にする */
export function jobLabel(job: string): string {
  const [kind = "", place = "", date = "", raceNo] = job.split("/");
  if (job === "today" || job === "hold/today") return "本日の開催";
  if (job === "players") return "選手の一覧";
  if (kind === "hold") return `${placeName(Number(date))}の最近の開催の一覧`;
  if (kind === "recent") return `${placeName(Number(place))}の最近の開催`;
  if (kind === "profile") return `選手 ${place} のプロフィール`;
  if (kind === "day") return `${placeName(Number(place))} ${date}`;
  if (raceNo) return `${placeName(Number(place))} ${date} ${raceNo}R ${KINDS[kind] ?? kind}`;
  return job;
}
