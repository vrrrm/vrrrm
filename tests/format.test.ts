import assert from "node:assert/strict";
import { test } from "node:test";
import type { DayRow } from "../src/api.ts";
import {
  comboLabel,
  comboMark,
  dayLabel,
  finishLabel,
  importLabel,
  jobLabel,
  missingOdds,
  monthLabel,
  progressLabel,
  remaining,
  requestCount,
  meetingName,
  oddsLabel,
  oddsRange,
  payoutLabel,
  personName,
  placeName,
  raceNotes,
  rate,
  seconds,
  sendingTime,
  signed,
  sizeLabel,
  tightName,
  timeLabel,
  trackLabel,
} from "../src/format.ts";
import { pick, pickList, pickText } from "../src/pick.ts";

test("時間は、公式と同じ桁数で出す", () => {
  assert.equal(seconds(3460, 2), "3.46");
  assert.equal(seconds(3400, 3), "3.400");
  assert.equal(seconds(0, 2), "0.00");
  assert.equal(seconds(-20, 2), "-0.02");
  assert.equal(seconds(null, 2), "");
});

test("日付に曜日を付ける", () => {
  assert.equal(dayLabel("2026-12-26"), "12/26(土)");
  assert.equal(dayLabel("2026-03-01", true), "2026/3/1(日)");
  assert.equal(monthLabel("2026-03"), "2026年3月");
  assert.equal(timeLabel("2026-12-30T01:31:51"), "12/30 01:31");
});

test("ファイルの大きさは、1 MB から MB で書く", () => {
  assert.equal(sizeLabel(4096), "5 KB");
  assert.equal(sizeLabel(999_999), "1000 KB");
  assert.equal(sizeLabel(7_516_192), "7.5 MB");
});

test("残りの時間は、近づくほど細かく出す", () => {
  const until = "2026-12-31T16:39:00";
  assert.equal(remaining("2026-12-31T15:19:01", until), "1時間19分");
  assert.equal(remaining("2026-12-31T15:39:00", until), "1時間0分");
  assert.equal(remaining("2026-12-31T16:29:00", until), "10分");
  assert.equal(remaining("2026-12-31T16:29:01", until), "9分59秒");
  assert.equal(remaining("2026-12-31T16:38:55", until), "5秒");
  assert.equal(remaining("2026-12-31T16:40:00", until), "0秒");
});

test("反則と戒告は言葉で出し、知らないコードはそのまま出す", () => {
  const none = { foulCode: null, warned: false, retrial: false };
  assert.equal(raceNotes(none), "");
  assert.equal(raceNotes({ ...none, foulCode: "F" }), "フライング");
  assert.equal(raceNotes({ ...none, foulCode: "Z" }), "Z");
  assert.equal(raceNotes({ foulCode: "W", warned: true, retrial: true }), "スタート戒告、競走戒告、再試走");
});

test("オッズは 1000 倍以上で小数を出さない", () => {
  assert.equal(oddsLabel(2), "2.0");
  assert.equal(oddsLabel(999.9), "999.9");
  assert.equal(oddsLabel(2324), "2324");
  assert.equal(oddsRange(1.1, 1.4), "1.1 - 1.4");
  assert.equal(oddsRange(5.5, 5.5), "5.5");
  assert.equal(oddsRange(null, null), "票なし");
});

test("着順どおりに当てる賭式だけ矢印でつなぐ", () => {
  assert.equal(comboLabel("rt3", [4, 5, 7]), "4 → 5 → 7");
  assert.equal(comboLabel("rf3", [4, 5, 7]), "4 - 5 - 7");
  assert.equal(comboLabel("tns", ["4"]), "4");
  assert.equal(comboMark("rtw", [4, 5]), "4→5");
  assert.equal(comboMark("wid", [4, 5]), "4-5");
});

test("着のない選手には理由を出す", () => {
  const label = (finishOrder: number | null, accidentName: string | null, voided = false) =>
    finishLabel({ finishOrder, accidentName, voided });
  assert.equal(label(1, null), "1");
  assert.equal(label(null, "落車"), "落車");
  assert.equal(label(null, null), "着なし");
  assert.equal(label(null, null, true), "不成立");
  assert.equal(label(null, "他落", true), "他落(不成立)");
});

test("名前の空白を1つにそろえる", () => {
  assert.equal(personName("架空　　一郎"), "架空 一郎");
  assert.equal(personName(" 架空 一郎 "), "架空 一郎");
});

test("場の名前の、字の間の空白を取る", () => {
  assert.equal(tightName("浜　松"), "浜松");
  assert.equal(tightName("伊勢崎"), "伊勢崎");
});

test("開催名から、場と日付で分かる部分を除く", () => {
  assert.equal(meetingName("令和８年度架空市営　普通開催　１２／２４～"), "普通開催");
  assert.equal(meetingName("令和８年度架空市営　架空アフター５　１／１６～"), "架空アフター5");
  assert.equal(meetingName("令和８年度ＧⅠ架空記念杯"), "GⅠ架空記念杯");
  assert.equal(meetingName("第40回ＳＧ架空選手権"), "第40回SG架空選手権");
  assert.equal(meetingName("架空フェスタ"), "架空フェスタ");
  assert.equal(meetingName("令和８年度"), "令和８年度", "何も残らないなら、元のまま出す");
});

test("知らないコードを、知っているふりをして出さない", () => {
  assert.equal(placeName(3), "伊勢崎");
  assert.equal(placeName(9), "場9");
  assert.equal(placeName(null), "");
  assert.equal(trackLabel(5), "斑");
  assert.equal(trackLabel(0), "良");
  assert.equal(trackLabel(2), "風");
  assert.equal(trackLabel(4), "荒");
  assert.equal(trackLabel(3), "油");
  assert.equal(trackLabel(6), "");
  assert.equal(trackLabel(null), "");
});

test("集まり具合。結果がそろっても、オッズが欠けていれば分かる", () => {
  const day = { finalRaceNo: 12, races: 12, results: 12, noResult: 0, odds: 12 } as DayRow;
  assert.equal(progressLabel(day), "12R");
  assert.equal(progressLabel({ ...day, results: 11 }), "結果 11/12R");
  assert.equal(progressLabel({ ...day, results: 11, noResult: 1 }), "11R", "もう出てこない結果は待たない");
  assert.equal(progressLabel({ ...day, odds: 9 }), "オッズ 9/12R");
  assert.equal(progressLabel({ ...day, results: 11, odds: 9 }), "結果 11/12R", "結果が先");
  assert.equal(progressLabel({ ...day, finalRaceNo: null, odds: 0 }), "結果 12/?R");
  assert.equal(progressLabel({ ...day, races: 0, results: 0, odds: 0 }), "未収集");
  assert.equal(missingOdds({ ...day, odds: 9 }), 3);
  assert.equal(missingOdds({ ...day, finalRaceNo: null, races: 5, odds: 4 }), 1);
  assert.equal(missingOdds({ ...day, finalRaceNo: null, races: 5, odds: 6 }), 0);
});

test("送り終えるまでの時間は、幅を付けて出す", () => {
  assert.equal(sendingTime(960), "約 32〜48 分");
  assert.equal(sendingTime(48), "約 2〜3 分");
  assert.equal(sendingTime(3), "約 1 分");
});

test("集めるのに送る件数の見当を出す", () => {
  const day = { finalRaceNo: 12, races: 12, results: 12, noResult: 0, odds: 12 } as DayRow;
  const none = { ...day, races: 0, results: 0, odds: 0 };
  assert.equal(requestCount(none), 48);
  assert.equal(requestCount({ ...none, finalRaceNo: 8 }), 32);
  assert.equal(requestCount({ ...none, finalRaceNo: null }), 48, "最終レースが分からない");
  assert.equal(requestCount({ ...day, odds: 9 }), 3);
  assert.equal(requestCount({ ...none, races: 1 }), 46, "1R の情報だけで止まった日");
  assert.equal(requestCount(day), 0);
  assert.equal(requestCount({ ...day, results: 11 }), 1);
  assert.equal(requestCount({ ...day, results: 11, noResult: 1 }), 0);
});

test("取り込んだ結果を言葉にする", () => {
  const none = { memosAdded: 0, memosUpdated: 0, memosKept: 0, favoritesAdded: 0, favoritesKept: 0 };
  assert.equal(importLabel(none), "取り込みました。メモ: なし / お気に入り: なし");
  assert.equal(
    importLabel({ memosAdded: 2, memosUpdated: 1, memosKept: 3, favoritesAdded: 0, favoritesKept: 4 }),
    "取り込みました。メモ: 2 件を追加、1 件を新しい内容に更新、3 件はそのまま / お気に入り: 4 人はそのまま",
  );
});

test("払戻は、ふだんと違うときだけ種類も出す", () => {
  assert.equal(payoutLabel({ refundYen: 12340, typeName: "通常" }), "12,340円");
  assert.equal(payoutLabel({ refundYen: 70, typeName: "特払い" }), "70円 (特払い)");
  assert.equal(payoutLabel({ refundYen: null, typeName: null }), "-");
});

test("割合", () => {
  assert.equal(rate(1, 3), "33.3%");
  assert.equal(rate(0, 0), "-");
});

test("依頼を読める言葉にする", () => {
  assert.equal(jobLabel("result/3/2026-12-26/1"), "伊勢崎 2026-12-26 1R 結果");
  assert.equal(jobLabel("hold/today"), "本日の開催");
  assert.equal(jobLabel("hold/recent/3"), "伊勢崎の最近の開催の一覧");
  assert.equal(jobLabel("recent/3"), "伊勢崎の最近の開催");
  assert.equal(jobLabel("day/3/2026-12-26"), "伊勢崎 2026-12-26");
  assert.equal(jobLabel("profile/0001"), "選手 0001 のプロフィール");
});

test("形の分からない応答でも、読めた値だけを拾う", () => {
  const body = { a: { b: " 値 ", n: 0, blank: "", list: [1] } };
  assert.equal(pickText(body, "a.b"), "値");
  assert.equal(pickText(body, "a.n"), "0");
  assert.equal(pickText(body, "a.blank"), null);
  assert.equal(pickText(body, "a.list"), null);
  assert.equal(pickText(null, "a.b"), null);
  assert.equal(pick(body, "a.b.c"), undefined);
  assert.deepEqual(pickList(body, "a.list"), [1]);
  assert.deepEqual(pickList(body, "a.b"), []);
});

test("上げ下げには符号を付け、丸めて 0 なら付けない", () => {
  assert.deepEqual([2.5, -1.2, 0, 0.04, -0.04, null].map(signed), ["+2.5", "-1.2", "0.0", "0.0", "0.0", "-"]);
});
