// ボタンを押して送り、返ってきた内容で画面が変わるところまでを確かめる。相手は PC の中の偽のサイトで、公式サイトには送らない
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, afterEach, before, test } from "node:test";
import { DatabaseSync } from "node:sqlite";
import { makeDemo, openApp, readAll, readRaw, removeDemo, type App } from "./app.ts";
import { openSite, type Sent } from "./site.ts";

let demo: ReturnType<typeof makeDemo>;
/** 架空の開催の、今日 */
let today: string;
let app: App | undefined;
let site: Awaited<ReturnType<typeof openSite>> | undefined;

const dayBefore = (days: number) => new Date(Date.parse(today) - days * 86_400_000).toISOString().slice(0, 10);
/** 答え方を決めて、アプリを開く。`time` は今日の時刻で、なければ画面も本当の時刻で動く */
const start = async (answer: (sent: Sent) => unknown, time?: string) => {
  site = await openSite(answer);
  app = await openApp(demo, { now: time && `${today}T${time}`, site: site.url });
  return { app, sent: site.sent };
};
const stop = async () => {
  await app?.close();
  site?.close();
  app = site = undefined;
};

before(() => {
  demo = makeDemo();
  today = readRaw(demo.db, "hold/today").today[0].periodStartDate;
  // 収集の時計はずらせない。テストを動かす時刻によらず、架空の朝に取ったものより、今から取るもののほうを新しくする
  const conn = new DatabaseSync(demo.db);
  conn.exec(`UPDATE resource_state SET checked_at = '${today}T00:00:00' WHERE checked_at >= '${today}'`);
  conn.close();
});

// 途中で失敗しても、偽のサイトを閉じる。開いたままだと、テストが終わらない
afterEach(stop);

after(() => {
  if (demo) removeDemo(demo.dir);
});

test("知らせた後に発走が遅れても、新しい締切の前に、もう一度知らせる", async () => {
  // 1R の締切を、10:27 から 10:47 へ
  const late = structuredClone(readRaw(demo.db, "hold/today"));
  assert.equal(late.today[0].nowRaceNo, 1);
  Object.assign(late.today[0], { raceStartTime: "10:49", telvoteTime: "10:47" });
  const answer = ({ path }: Sent) => (path.endsWith("/Hold/Today") ? late : undefined);

  const first = await start(answer, "10:21:57");
  await first.app.click("article.card button.toggle", "締切前に知らせる");
  await first.app.until("table.alerts td", "10:22 に知らせました");
  await first.app.until("table.alerts td", "10:27");
  await first.app.click("button", "公式サイトで確認");
  await first.app.until("table.alerts td", "10:47");
  await first.app.until("table.alerts td", "5 分前に知らせます");
  assert.deepEqual(first.sent.map((s) => s.path), ["/race_info/", "/race_info/XML/Hold/Today"]);
  await stop();

  const second = await start(answer, "10:41:57");
  await second.app.until("table.alerts td", "10:42 に知らせました");
  assert.equal(second.sent.length, 0, "知らせるために送ることはしない");
});

test("全場の期間を選ぶと、出ていた件数だけを送る", async () => {
  // 一昨日の伊勢崎は、オッズが3レース分足りない。ほかの場は、開催があったか分からない
  const taken = new Set(readAll(demo.db, `odds/3/${dayBefore(2)}/%`).map(([name]) => Number(name.split("/").at(-1))));
  const missing = Array.from({ length: 12 }, (_, i) => i + 1).filter((no) => !taken.has(no));
  assert.equal(missing.length, 3);
  const odds = readRaw(demo.db, `odds/3/${dayBefore(1)}/1`);
  // 「該当なし」をいつ取り直すかは、確かめた時刻で決まる。画面と収集の時計をそろえておく
  const opened = await start(({ path, body }) => (path.endsWith("/Odds") && body.placeCode === 3 ? odds : undefined));
  await opened.app.click("button.tab", "データ収集");
  assert.equal(await opened.app.js(`[...document.querySelectorAll("button")].find((b) => b.textContent === "この期間").disabled`), true);
  await opened.app.fill(".range select", "");
  assert.equal(await opened.app.count("button", "この場の最近の開催"), 0);
  await opened.app.fill(".range input", dayBefore(2));
  await opened.app.until("fieldset", "まず約 7 件を送ります");
  await opened.app.until("fieldset", "開催があったと分かっているのは、1 日分です。ほかの 4 日分は、1件ずつ送って確かめます。");
  assert.equal(opened.sent.length, 0, "数えるだけでは送らない");

  await opened.app.click("button", "この期間");
  await opened.app.until("fieldset", "今は、この期間に送るものはありません。", 60_000);
  const what = opened.sent.map(({ path, body }) => (body ? `${path.split("/").at(-1)} ${body.placeCode} ${body.raceNo}` : path));
  assert.deepEqual(what.toSorted(), [
    "/race_info/",
    ...missing.map((no) => `Odds 3 ${no}`),
    ...[2, 4, 5, 6].map((place) => `OtherRaceInfo ${place} 1`),
  ].toSorted());
  assert.ok(opened.sent.every((s) => !s.body || s.body.raceDate === dayBefore(2)));
  assert.deepEqual(opened.app.errors, []);
});

test("入れた直後は、案内のとおりに押すだけで、最初の1日分が集まる", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vrrrm-first-"));
  const date = dayBefore(1);
  // 早く終わるように、昨日の伊勢崎が 1R だけだったことにする
  const recent = [{ ...readRaw(demo.db, "hold/recent/3")[0], raceList: [{ raceDate: date, finalRaceNo: 1 }] }];
  const KINDS: Record<string, string> = { OtherRaceInfo: "info", Program: "program", RaceResult: "result", Odds: "odds" };
  site = await openSite(({ path, body }) => {
    if (path.endsWith("/Hold/Recent")) return body.placeCode === 3 ? recent : undefined;
    const kind = KINDS[path.split("/").at(-1)!];
    const answer = kind && readRaw(demo.db, `${kind}/${body.placeCode}/${body.raceDate}/${body.raceNo}`);
    return kind === "info" ? { ...answer, finalRaceNo: 1 } : answer;
  });
  try {
    const first = (app = await openApp({ dir, db: path.join(dir, "first.db") }, { site: site.url }));
    await first.until("article.card.first", "まだレースを集めていません。");
    assert.equal(await first.count("table.recent"), 0);
    await first.click("article.card.first button", "1日分を集めてみる");
    await first.until("article.card.first h3", "最初の1日分を集める");
    assert.equal(site.sent.length, 0, "開いただけでは送らない");
    await first.click("article.card.first button", "伊勢崎");
    await first.click("aside button.item", "未収集");
    await first.click(".content button", "この日の足りない分を集める");
    await first.until("table.lines td", "1R", 60_000);
    // 結果の後にオッズが届くと、足りないものがなくなる
    for (const end = Date.now() + 30_000; Date.now() < end && (await first.count(".content button", "足りない分")); ) {
      await new Promise((done) => setTimeout(done, 100));
    }
    assert.equal(await first.count(".content button", "足りない分"), 0, await first.text(".content"));
    assert.deepEqual(site.sent.map((s) => s.path).toSorted(), [
      "/race_info/",
      "/race_info/Odds",
      "/race_info/OtherRaceInfo",
      "/race_info/Program",
      "/race_info/RaceResult",
      "/race_info/XML/Hold/Recent",
    ]);
    await first.click("button.tab", "本日の開催");
    await first.until("table.recent td", "伊勢崎");
    assert.equal(await first.count("article.card.first"), 0);
    assert.deepEqual(first.errors, []);
  } finally {
    await stop();
    removeDemo(dir);
  }
});
