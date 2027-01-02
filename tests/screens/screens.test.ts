import assert from "node:assert/strict";
import fs from "node:fs";
import { after, before, test } from "node:test";
import { setTimeout as sleep } from "node:timers/promises";
import {
  countRuns,
  expectedVersus,
  makeDemo,
  openApp,
  openDay,
  readAll,
  readRaw,
  removeDemo,
  SIZE,
  yesterday,
  type App,
} from "./app.ts";
import { dayLabel, monthLabel } from "../../src/format.ts";

let demo: ReturnType<typeof makeDemo>;
let app: App;
/** 昨日。伊勢崎の最終日 */
let day: string;

const name = (raw: string) => raw.replace(/\s+/g, " ");
/** 名前の前にある、お気に入りのボタンを除く */
const unstarred = (cell: string) => name(cell).replace(/^[☆★] ?/, "");
const PLACES = new Map([[2, "川口"], [3, "伊勢崎"], [4, "浜松"], [5, "飯塚"], [6, "山陽"]]);
const openRace = async (raceNo: number, label?: string) => {
  await openDay(app, day, label);
  await app.click(".chips button", `${raceNo}R`);
  await app.until("h3", `${raceNo}R `);
};

interface Run {
  place: number;
  date: string;
  track: number;
  counted: boolean;
  /** 完走したときの着順 */
  order?: number;
  handicap?: number;
  /** 周の番号の順に並べた順位。最後まで走っていれば、終わりはゴール */
  ranks?: number[];
  full?: boolean;
  /** 試走タイム、競走タイム、ST。秒。記録がなければ 0 */
  times: Record<"試走タイム" | "競走タイム" | "ST", number>;
}

/** 保存した応答だけから集めた、この選手の走。集めた結果があれば、過去成績より優先する */
function runsOf(code: string): Map<string, Run> {
  const runs = new Map<string, Run>();
  const finished = (order: number) => (order >= 1 && order <= 8 ? order : undefined);
  const counted = (r: any) => finished(r.order) !== undefined || (!!r.accidentName && !r.accidentName.startsWith("欠"));
  for (const [, body] of readAll(demo.db, "program/%")) {
    for (const list of Object.keys(body).filter((key) => /^latest(3|10|5\w+Track)List$/.test(key))) {
      const value = body[list][code];
      for (const r of Array.isArray(value) ? value : (value?.raceList ?? [])) {
        const order = Number(r.order);
        runs.set(`${r.placeCode}/${r.raceDate}/${r.raceNo}`, {
          place: r.placeCode,
          date: r.raceDate,
          track: r.situationCode,
          counted: !r.materializedName && counted({ ...r, order }),
          order: finished(order),
          times: { 試走タイム: Number(r.trialTime), 競走タイム: Number(r.raceTime), ST: Number(r.stTime) },
        });
      }
    }
  }
  for (const [resource, { raceResult, grandNoteList, refundInfo }] of readAll(demo.db, "result/%")) {
    const row = raceResult.find((r: any) => r.playerCode === code);
    if (!row) continue;
    const race = resource.slice("result/".length);
    const entry = readRaw(demo.db, `program/${race}`).playerList.find((p: any) => p.playerCode === code);
    const ranks: number[] = grandNoteList
      .toSorted((a: any, b: any) => a.lapNo - b.lapNo)
      .flatMap((lap: any) => lap.rankList.filter((r: any) => Number(r.carNo) === row.carNo).map((r: any) => r.rank));
    runs.set(race, {
      place: Number(race.split("/")[0]),
      date: race.split("/")[1]!,
      track: readRaw(demo.db, `info/${race}`).raceSituationCode,
      counted: refundInfo.tns.typeName !== "不成立" && counted(row),
      order: finished(row.order),
      handicap: entry.handicap,
      ranks,
      full: ranks.length === grandNoteList.length,
      times: { 試走タイム: Number(entry.trialRunTime), 競走タイム: Number(row.raceTime), ST: Number(row.st) },
    });
  }
  return runs;
}

before(async () => {
  demo = makeDemo();
  const [today] = readRaw(demo.db, "hold/today").today;
  day = yesterday(demo.db);
  // 今日の 1R の締切(10:27)の、5分と少し前から始める
  app = await openApp(demo, { now: `${today.periodStartDate}T10:21:57` });
});

after(async () => {
  await app?.close();
  if (demo) removeDemo(demo.dir);
});

test("締切までの残りが分かり、選んだレースだけを締切前に知らせる", async () => {
  await app.until("article.card .deadline", "締切 10:27 まで");
  assert.match(await app.text("article.card .deadline"), /まで [45]分\d+秒[^]*\n08:30 に確かめた時刻です。/);
  await app.click("article.card button.toggle", "締切前に知らせる");
  await app.until("article.card button.toggle[aria-pressed='true']");
  await app.until("table.alerts td", "10:22 に知らせました");
  assert.deepEqual((await app.cells("table.alerts")).map((r) => r.slice(0, 5)), [["10:27", "10:29", "川口", "1R", "見本杯予選"]]);

  // 2R はレースの画面から選び、一覧から外す
  await app.click("article.card button", "レースを見る");
  await app.click(".chips button", "2R");
  await app.until(".deadline", "締切 10:57 まで 3");
  await app.click(".deadline button.toggle");
  await app.until(".deadline", "5 分前に知らせます。");
  await app.click("button.tab", "本日の開催");
  await app.until("table.alerts td", "5 分前に知らせます");
  await app.click("table.alerts tr:nth-child(2) button", "外す");
  assert.equal((await app.cells("table.alerts")).length, 1);
  const alerts = await app.js(`window.__TAURI_INTERNALS__.invoke("alerts")`);
  assert.deepEqual(alerts.races.map((r: any) => [r.raceNo, r.notifiedAt?.slice(11, 16)]), [[1, "10:22"]]);
});

test("本日の開催から、発走前のレースを開ける", async () => {
  await app.until("article.card", "川口");
  assert.match(await app.text("article.card"), /1R \/ 見本杯予選 \/ 3100m \/ 発走 10:29/);
  await app.click("article.card button", "レースを見る");
  await app.until("p", "結果はまだありません。");
  assert.equal((await app.cells("table.entries")).length, 8);
  const [today] = readRaw(demo.db, "hold/today").today;
  const info = readRaw(demo.db, `info/${today.placeCode}/${today.periodStartDate}/1`);
  const [, month, date] = today.periodStartDate.split("-").map(Number);
  const text = await app.text("p.weather");
  assert.ok(text.startsWith(`場の天候(${month}/${date} 08:30 時点): ${info.weather} / `), text);
  assert.ok(text.includes(`気温 ${Number(info.temp)}℃`), text);
});

test("お気に入りの選手が乗るレースと、これからの開催が分かる", async () => {
  await app.click("button.tab", "本日の開催");
  const { today: [now], tomorrow, next } = readRaw(demo.db, "hold/today");
  const favorites = (await app.js(`window.__TAURI_INTERNALS__.invoke("players", { filter: { favorites: true } })`)).players;
  const codes = favorites.map((p: any) => p.code);
  const expected = readAll(demo.db, `program/${now.placeCode}/${now.periodStartDate}/%`).flatMap(([resource, body]) =>
    body.playerList
      .filter((p: any) => codes.includes(p.playerCode))
      .map((p: any) => ["今日", `${resource.split("/").at(-1)}R`, `${p.carNo}`, name(p.playerName), `${p.handicap}m`]),
  );
  assert.ok(expected.length > 0, "お気に入りの選手が、今日は乗らない");
  assert.deepEqual((await app.cells("table.favorites")).map((r) => [0, 3, 5, 6, 7].map((i) => r[i])), expected);
  const coming = await app.cells("table.coming");
  assert.deepEqual(coming.map((r) => r[0]), ["明日(2日目)", "次の開催"]);
  assert.deepEqual([coming[0]?.[1], coming[1]?.[1]], ["川口", "浜松"]);
  assert.equal(coming.length, tomorrow.length + next.length);
});

test("お気に入りの選手が乗るレースは、1つずつでも、まとめてでも、締切前に知らせられる", async () => {
  await app.click("button.tab", "本日の開催");
  await app.until("table.favorites tbody tr");
  const invoke = (command: string) => app.js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)})`);
  const chosen = async () => (await invoke("alerts")).races.map((r: any) => r.raceNo);
  const before: number[] = await chosen();
  // 1つのレースに、お気に入りが2人乗るようにする
  const [one] = (await invoke("today")).favorites;
  const mate = readRaw(demo.db, `program/${one.place}/${one.date}/${one.raceNo}`).playerList
    .find((p: any) => p.playerCode !== one.playerCode && !p.absent).playerCode;
  const favor = (on: boolean) =>
    app.js(`window.__TAURI_INTERNALS__.invoke("set_favorite", { code: "${mate}", on: ${on} })`);
  await favor(true);
  await app.click("button.tab", "検索");
  await app.click("button.tab", "本日の開催");
  await app.until("table.favorites tbody tr");
  // 今は 10:22。1R は 10:27 に締め切る
  const rides = (await invoke("today")).favorites.filter((r: any) => !r.absent);
  const races: number[] = [...new Set<number>(rides.map((r: any) => r.raceNo))];
  assert.ok(races.length > 1, "お気に入りの選手が、1つのレースにしか乗らない");
  assert.ok(races.length < rides.length);
  await app.until("table.favorites tr:nth-child(2)");
  assert.equal(await app.count("table.favorites button.toggle"), rides.length);

  const button = `table.favorites button.toggle[aria-pressed="false"]`;
  const top = () => app.js(`document.querySelector("table.favorites").getBoundingClientRect().top`);
  const [seen, free] = [await top(), await app.count(button)];
  const [first] = races.filter((no) => !before.includes(no));
  await app.click(button);
  await app.until("table.alerts td", "5 分前に知らせます");
  assert.deepEqual(await chosen(), [...before, first].sort((a, b) => a! - b!));
  assert.equal(await app.count(button), free - rides.filter((r: any) => r.raceNo === first).length);
  assert.equal(await top(), seen, "続けて押せるように、表は動かない");

  const all = "レースとも締切前に知らせる";
  await app.click("button.toggle[aria-pressed='false']", `${races.length} ${all}`);
  await app.until("button.toggle[aria-pressed='true']", all);
  assert.deepEqual(await chosen(), [...new Set([...before, ...races])].sort((a, b) => a - b));
  assert.equal(await app.count(button), 0);
  await app.click("button.toggle", all);
  await app.until("button.toggle[aria-pressed='false']", all);
  assert.deepEqual(await chosen(), before.filter((no) => !races.includes(no)), "まとめて外せる");
  await favor(false);
});

test("集めてある最近の開催が、本日の開催の下に新しい順に並ぶ", async () => {
  const collected = new Map<string, Set<string>>();
  for (const [resource] of [...readAll(demo.db, "program/%"), ...readAll(demo.db, "result/%")]) {
    const [, place, date, no] = resource.split("/") as [string, string, string, string];
    if (date > day) continue;
    const key = `${date}/${place}`;
    collected.set(key, (collected.get(key) ?? new Set()).add(no));
  }
  const newest = [...collected.keys()].sort((a, b) => (a.slice(0, 10) === b.slice(0, 10) ? a.localeCompare(b) : b.localeCompare(a)));
  assert.ok(newest.length > 2);
  await app.click("button.tab", "本日の開催");
  await app.until("table.recent");
  const rows = await app.cells("table.recent");
  assert.deepEqual(
    rows.map(([date, place]) => [date, place]),
    newest.slice(0, 5).map((key) => [dayLabel(key.slice(0, 10), true), PLACES.get(Number(key.slice(11)))]),
  );
  assert.equal(await app.count("article.card.first"), 0, "集めてあれば、はじめの案内は出さない");
  await app.click("table.recent button", dayLabel(day, true));
  await app.until(".content h2", `伊勢崎 ${dayLabel(day, true)}`);
  await app.click("button.tab", "本日の開催");
  await app.click("button", "開催の一覧を開く");
  await app.until("aside h2", "開催一覧");
});

test("1日の結果の表は、保存した応答と同じで、行を押すとそのレースが開く", async () => {
  await openDay(app, day);
  await app.until(".chips button[aria-current]", "一覧");
  const expected = [];
  for (let no = 1; no <= 12; no += 1) {
    const { raceResult, refundInfo } = readRaw(demo.db, `result/3/${day}/${no}`);
    const info = readRaw(demo.db, `info/3/${day}/${no}`);
    const top = [1, 2, 3].map((order) =>
      raceResult.filter((r: any) => r.order === order).map((r: any) => `${r.carNo} ${name(r.playerName)}`).join("\n"),
    );
    const [trifecta] = refundInfo.rt3.list;
    expected.push([
      `${no}R`,
      info.raceStartTime,
      info.raceName,
      ...top,
      String(refundInfo.tns.list[0].pop),
      `${trifecta.refund.toLocaleString()}円 ${trifecta.pop}番人気`,
    ]);
  }
  assert.deepEqual((await app.cells("table.lines")).map((r) => r.map(name)), expected.map((r) => r.map(name)));
  assert.equal(await app.count("table.lines .memo-mark"), 2);

  // 選手の名前は選手の画面を、行のほかの場所はレースを開く
  await app.click("table.lines tr:nth-child(3) td:nth-child(3)");
  await app.until("h3", "3R ");
  assert.equal(await app.count("table.lines"), 0);
  await app.click(".chips button", "一覧");
  await app.click("table.lines tr:nth-child(4) td:nth-child(4) button.link");
  await app.until("button.tab[aria-current]", "選手");
  await app.click("button.tab", "開催・レース");
  // 一覧の次は 1R。1R より前へは戻らない
  await app.until("table.lines tbody tr");
  await app.until(".races button:disabled", "前のレース");
  await app.press("ArrowRight");
  await app.until("h3", "1R ");
  await app.click("button.tab", "本日の開催");
});

test("開催は月ごとに畳まれ、日付で移れる", async () => {
  // 開催日。最近の開催の一覧か、集めた出走表にある
  const held = new Set(
    readAll(demo.db, "program/%").map(([resource]) => {
      const [, place, date] = resource.split("/");
      return `${date}/${place}`;
    }),
  );
  for (const [, meetings] of readAll(demo.db, "hold/recent/%")) {
    for (const m of meetings) for (const r of m.raceList) held.add(`${r.raceDate}/${m.placeCode}`);
  }
  const days = [...held].sort();
  const count = (month: string) => days.filter((key) => key.startsWith(month)).length;
  const months = [...new Set(days.map((key) => key.slice(0, 7)))].reverse();
  const last = months.at(-1)!;
  assert.ok(months.length > 2 && last !== day.slice(0, 7));

  await openDay(app, day);
  const headings = (): Promise<[string, string][]> =>
    app.js(`[...document.querySelectorAll("aside button.month:not(.gaps *)")].map((b) => [b.textContent, b.ariaExpanded])`);
  // いちばん新しい月と、開いている開催の月だけが開いている
  const open = new Set([months[0], day.slice(0, 7)]);
  assert.deepEqual(
    await headings(),
    months.map((month) => [`${monthLabel(month)} ${count(month)} 日分`, String(open.has(month))]),
  );
  const shown = [...open].reduce((sum, month) => sum + count(month!), 0);
  const items = () => app.count("aside button.item:not(.gaps *)");
  assert.equal(await items(), shown);

  // 畳んである月の日も、日付を入れれば出て、見えるところまで動く
  const oldest = days[0]!.slice(0, 10);
  await app.fill("aside input[type=date]", oldest);
  await app.until("aside h3[aria-current]", dayLabel(oldest, true));
  assert.equal(await items(), shown + count(last));
  const inside = `(() => {
    const [box, h] = ["aside", "aside h3[aria-current]"].map((s) => document.querySelector(s).getBoundingClientRect());
    return h.top >= box.top && h.bottom <= box.bottom;
  })()`;
  assert.ok(await app.js(inside), "見えるところにない");
  const next = new Date(Date.parse(oldest) + 3 * 86_400_000).toISOString().slice(0, 10);
  assert.ok(!days.some((key) => key.startsWith(next)));
  await app.fill("aside input[type=date]", next);
  await app.until("aside [role=status]", "この日の開催は、一覧にありません。");
  await app.fill("aside input[type=date]", "");
  await app.click("aside button.month", monthLabel(last));
  assert.equal(await items(), shown);
});

test("結果と出走表は、保存した応答と同じ", async () => {
  await openRace(12);
  await app.until("table.results");
  const { raceResult } = readRaw(demo.db, `result/3/${day}/12`);
  assert.deepEqual(
    (await app.cells("table.results")).map((r) => [r[0], r[1], r[2], r[5], r[6], r[7]]),
    raceResult.map((r: any) => [`${r.order}`, `${r.carNo}`, name(r.playerName), r.traialTime, r.raceTime, r.st]),
  );
  const { playerList } = readRaw(demo.db, `program/3/${day}/12`);
  assert.deepEqual(
    (await app.cells("table.entries")).map(([car, rider, ...r]) => [car, unstarred(rider!), ...r.slice(0, 3)]),
    playerList.map((p: any) => [`${p.carNo}`, name(p.playerName), `${p.age}`, p.rank, `${p.handicap}m`]),
  );
  // 走り終えたレースには、発走時の天候だけを出す。場の天候は、その後に変わっている
  const info = readRaw(demo.db, `info/3/${day}/12`);
  assert.notEqual(info.temp, info.raceTemp);
  const text = await app.text("p.weather");
  assert.ok(text.startsWith(`発走時: ${info.raceWeather} / `) && text.includes(`気温 ${Number(info.raceTemp)}℃`), text);
  assert.ok(!text.includes("場の天候"), text);
});

test("今節の着順は、保存した応答から集めた着順と同じ", async () => {
  await openRace(12);
  const { periodStartDate: start } = readRaw(demo.db, `info/3/${day}/12`);
  const dates = [2, 1].map((ago) => new Date(Date.parse(day) - ago * 86_400_000).toISOString().slice(0, 10));
  assert.equal(dates[0], start);
  const expected = readRaw(demo.db, `program/3/${day}/12`).playerList.map(({ playerCode }: any) => {
    const runs = [...runsOf(playerCode).values()];
    return dates.map((date) => runs.find((r) => r.place === 3 && r.date === date)?.order ?? "?");
  });
  assert.ok(expected.flat().filter((order: unknown) => order !== "?").length > 8);
  const shown = (await app.cells("table.entries")).map((r) => r.at(-1)!.split(/\s+/));
  const known = (rows: unknown[][]) => rows.map((row, i) => row.map((v, j) => (expected[i][j] === "?" ? "?" : String(v))));
  assert.deepEqual(known(shown), known(expected));
  // 初日のレースには出さない
  await app.click("button.tab", "本日の開催");
  await app.click("article.card button", "レースを見る");
  await app.until("p", "結果はまだありません。");
  assert.equal(await app.count("table.entries th", "今節"), 0);
  await openRace(12);
});

test("節のまとめは、保存した応答から集めた着順と同じ", async () => {
  await openDay(app, day);
  await app.click("button.toggle", "節のまとめ");
  await app.until("table.meeting tbody tr");
  const head = (await app.text("table.meeting thead")).split(/\s+/);
  const dates = [2, 1, 0].map((ago) => new Date(Date.parse(day) - ago * 86_400_000).toISOString().slice(0, 10));
  for (const [i, date] of dates.entries()) assert.ok(head.join(" ").includes(`${dayLabel(date)} ${i + 1}日目`), date);

  const codes: string[] = await app.js(
    `[...document.querySelectorAll("table.meeting tbody tr")].map((tr) => tr.cells[0].textContent)`,
  );
  const names = new Map(readRaw(demo.db, "players").flatMap((g: any) => g.playerList).map((p: any) => [name(p.playerName), p.playerCode]));
  const rows = await app.cells("table.meeting");
  const shown = rows.map((row, i) => [names.get(unstarred(codes[i]!)), ...row.slice(3).map((cell) => cell.replace(/\s+/g, " "))]);
  const expected = [...names.values()]
    .map((code: any) => {
      const runs = [...runsOf(code)].filter(([, r]) => r.place === 3 && dates.includes(r.date));
      const last = runs.map(([race]) => race.split("/")).map(([, date, no]) => `${date}/${no!.padStart(2, "0")}`).sort().at(-1);
      const of = (date: string) =>
        runs.filter(([, r]) => r.date === date).map(([race, r]) => `${r.order ?? "?"} ${race.split("/")[2]}R`).join(" ") || "-";
      return { last, order: Math.min(...runs.filter(([race]) => race.includes(last?.slice(0, 10) ?? "x")).map(([, r]) => r.order ?? 9)), row: [code, ...dates.map(of)] };
    })
    .filter((r) => r.last)
    .sort((a, b) => b.last!.localeCompare(a.last!) || a.order - b.order || a.row[0].localeCompare(b.row[0]));
  assert.ok(expected.length > 90, `${expected.length} 人`);
  // 着のない走は、表では事故の名前
  const plain = shown.map((row, i) => row.map((v, j) => (String(expected[i]?.row[j]).startsWith("?") ? expected[i]!.row[j] : v)));
  assert.deepEqual(plain, expected.map((r) => r.row));

  // 着順を押すと、そのレースが開く。日付を押すと、その日の一覧が開く
  const [, no] = shown[0]![3]!.split(" ");
  assert.equal(no, "12R", "最終日の最後のレースから並ぶ");
  await app.js(`document.querySelector("table.meeting tbody tr").cells[5].querySelector("button").click()`);
  await app.until("h3", `${no} `);
  await app.click("button.toggle", "節のまとめ");
  await app.click("table.meeting thead button", dayLabel(dates[0]!));
  await app.until(".content h2", dayLabel(dates[0]!, true));
  assert.equal(await app.count("table.meeting"), 0);
  // 出走表も結果も集めていない初日からも、同じ表が開く
  await app.click("button.toggle", "節のまとめ");
  await app.until("table.meeting tbody tr");
  assert.deepEqual(await app.cells("table.meeting"), rows);
  await openRace(12);
});

test("近況は、出走表の応答と同じ", async () => {
  const body = readRaw(demo.db, `program/3/${day}/12`);
  const expected = body.playerList.map((p: any) => {
    const [recent, half, career] = [body.latest90List, body.latest180List, body.winList].map((list) => list[p.playerCode]);
    const { 1: first, 2: second, 3: third, ohter } = recent.latest10OrderCount;
    const track = ({ rate2, ratio }: any) => `${rate2}% ${ratio}`;
    return {
      form: [
        [first, second, third, ohter].join("-"), `${p.rate2}%`, `${p.rate3}%`,
        recent.stAve, recent.goodTrackTraialAve, recent.goodTrackRaceAve, `0.${p.raceDev}`,
        `${recent.goodTrackRaceBest} ${recent.goodTrackRaceBestPlace}`,
        track(half.goodTrackOdds), track(half.wetTrackOdds),
      ],
      career: [
        career.thisYearWinCount, career.thisYearAdvanceFinalCount, career.totalWinCount,
        career.countOf1th, career.countOf2th, career.countOf3th,
      ].map((n) => n.toLocaleString()).concat([career.rate1, career.rate2, career.rate3].map((r) => `${r}%`)),
    };
  });
  assert.deepEqual((await app.cells("table.form")).map((r) => r.slice(2)), expected.map((e: any) => e.form));
  assert.deepEqual((await app.cells("table.career")).map((r) => r.slice(2)), expected.map((e: any) => e.career));
});

test("出走表と近況と成績は、どの見出しを押しても同じ順に並び、レースを移っても残る", async () => {
  const cars = async (table: string) => (await app.cells(`table.${table}`)).map(([car]) => Number(car));
  const riders = (no: number) => {
    const body = readRaw(demo.db, `program/3/${day}/${no}`);
    return body.playerList.map((p: any) => ({
      car: p.carNo as number,
      handicap: p.handicap as number,
      rank: "SAB".indexOf(p.rank[0]) * 1000 + Number(p.rank.slice(2)),
      st: Number(body.latest90List[p.playerCode].stAve),
      wins: body.winList[p.playerCode].totalWinCount as number,
    }));
  };
  const by = (no: number, value: (r: ReturnType<typeof riders>[number]) => number) =>
    riders(no).sort((a: any, b: any) => value(a) - value(b) || a.car - b.car).map((r: any) => r.car);
  const check = async (expected: number[], label: string) => {
    for (const table of ["entries", "form", "career"]) assert.deepEqual(await cars(table), expected, `${label}: ${table}`);
  };
  await openRace(12);
  await app.until("table.entries");
  await check([1, 2, 3, 4, 5, 6, 7, 8], "初め");

  await app.click("table.form button.sort", "平均ST");
  await check(by(12, (r) => r.st), "平均ST");
  await app.click("table.entries button.sort", "ランク");
  await check(by(12, (r) => r.rank), "ランク");
  await app.click("table.entries button.sort", "ランク");
  await check(by(12, (r) => -r.rank), "ランクの逆");
  assert.equal(await app.count("table.entries th[aria-sort='descending']", "ランク"), 1);
  await app.until(".heading.sorted", "ランクの逆順");
  // 今年の優勝と、通算の優勝は別の列
  await app.js(`${visible("table.career button.sort")}.filter((e) => e.textContent === "優勝")[1].click()`);
  await app.until(".heading.sorted", "通算の優勝の順");
  await check(by(12, (r) => -r.wins), "通算の優勝");
  assert.equal(await app.count("th[aria-sort]"), 1);

  await app.press("ArrowLeft");
  await app.until("h3", "11R ");
  await check(by(11, (r) => -r.wins), "前のレース");
  await app.click(".heading.sorted button", "車番順に戻す");
  await check([1, 2, 3, 4, 5, 6, 7, 8], "戻した後");
  assert.equal(await app.count("th[aria-sort]"), 0);
});

test("節のまとめは、ランクで並べ替えられ、レースを見て戻っても残る", async () => {
  const ranks = async () => (await app.cells("table.meeting")).map((r) => r[1]!);
  await openDay(app, day);
  await app.click("button.toggle", "節のまとめ");
  await app.until("table.meeting tbody tr");
  const before = await app.cells("table.meeting");
  await app.click("table.meeting button.sort", "ランク");
  const value = (rank: string) => "SAB".indexOf(rank[0]!) * 1000 + Number(rank.slice(2));
  const sorted = before.map((r) => r[1]!).sort((a, b) => value(a) - value(b));
  assert.deepEqual(await ranks(), sorted);
  await app.js(`document.querySelector("table.meeting tbody tr").cells[5].querySelector("button").click()`);
  await app.until("table.entries");
  assert.equal(await app.count("th[aria-sort]"), 0, "レースの表の並びは変えない");
  await app.click(".turns button", "戻る");
  await app.until("table.meeting tbody tr");
  assert.deepEqual(await ranks(), sorted);
  await app.click("table.meeting button.sort", "ランク");
  await app.click("table.meeting button.sort", "ランク");
  assert.deepEqual(await app.cells("table.meeting"), before, "3回目で、元の順に戻る");
  await openRace(12);
});

test("対戦成績は、保存した応答から数えた回数と同じ", async () => {
  const players = readRaw(demo.db, `program/3/${day}/12`).playerList.map((p: any) => p.playerCode);
  const expected = expectedVersus(countRuns(demo.db), `${day}/3/12`, players);
  assert.ok(expected.flat().filter((cell) => /\d/.test(cell)).length > 20, "対戦が少なすぎて、確かめたことにならない");
  assert.deepEqual((await app.cells("table.versus")).map((r) => r.slice(2)), expected);
});

test("グラフの元の値は、保存した応答と同じ", async () => {
  await app.until("figure.chart", "周回ごとの順位");
  await app.until("figure.chart", "11 時点分です。");
  await app.js(`document.querySelectorAll("figure details").forEach((d) => { d.open = true; })`);
  const last = (await app.cells("table.history-odds")).at(-1);
  assert.deepEqual(last?.slice(1), Object.values(readRaw(demo.db, `odds/3/${day}/12`).tnsOddsList));
});

test("単勝のほかの賭式の推移も、保存した応答と同じ", async () => {
  const saved = readAll(demo.db, `odds/3/${day}/12`).map(([, body]) => body);
  assert.equal(saved.length, 11);
  const labels = (): Promise<string[]> =>
    app.js(`[...document.querySelectorAll("table.history-odds th")].filter((e) => e.checkVisibility()).slice(1).map((e) => e.innerText)`);
  const history = async () => (await app.cells("table.history-odds")).map((r) => r.slice(1));
  const open = async (bet: string) => {
    await app.click(".chips button", bet);
    await app.until("figure.chart", `${bet}オッズの推移`);
    await app.js(`document.querySelectorAll("figure details").forEach((d) => { d.open = true; })`);
  };
  const value = (list: any, label: string) => label.split(/ [→-] /).reduce((v, car) => v[car], list);

  await open("3連単");
  await app.until("figure.chart", "336 通りのうち、5 通りを出しています。");
  // 表で選んだ買い目を足せて、8つを超えては選べない
  const boxes = `[...document.querySelectorAll("table.odds input")].filter((e) => e.checkVisibility())`;
  for (const i of [5, 100, 335]) {
    await app.js(`${boxes}[${i}].click()`);
    await sleep(100);
  }
  await app.until("figure.chart", "8 通りを出しています。");
  assert.deepEqual(await app.js(`${boxes}.map((e) => [e.checked, e.disabled].join()).filter((s) => s === "false,false").length`), 0);
  const trifecta = await labels();
  assert.equal(trifecta.length, 8);
  const plain = (odds: string) => (Number(odds) >= 1000 ? String(Number(odds)) : Number(odds).toFixed(1));
  assert.deepEqual(await history(), saved.map((s) => trifecta.map((label) => plain(value(s.rt3OddsList, label)))));

  await open("ワイド");
  const wide = await labels();
  assert.equal(wide.length, 5);
  const range = ({ min, max }: any) => (min === max ? plain(min) : `${plain(min)} - ${plain(max)}`);
  assert.deepEqual(await history(), saved.map((s) => wide.map((label) => range(value(s.widOddsList, label)))));
  // 賭式を戻しても、選んだ買い目は残る
  await open("3連単");
  assert.deepEqual(await labels(), trifecta);
  await open("単勝");
  assert.equal((await labels()).length, 8);
});

test("レースを前後に移っても、選んだ賭式と見ている部分は変わらない", async () => {
  await openRace(12);
  assert.equal(await app.count(".races button:disabled", "次のレース"), 1);
  await app.click(".chips button", "3連単");
  await app.until("figcaption", "3連単オッズの推移");
  const top = () =>
    app.js(`[...document.querySelectorAll(".race h4")].find((e) => e.checkVisibility() && e.textContent === "出走表").getBoundingClientRect().top`);
  await app.js(`{
    const content = [...document.querySelectorAll(".content")].find((e) => e.checkVisibility());
    content.scrollTop += ${await top()} - content.getBoundingClientRect().top - 80;
  }`);
  const seen = await top();
  for (const [key, race] of [["ArrowLeft", "11R "], ["ArrowLeft", "10R "], ["ArrowRight", "11R "], ["ArrowRight", "12R "]] as const) {
    await app.press(key);
    await app.until("h3", race);
    assert.ok(Math.abs((await top()) - seen) <= 1, `${race}で、見ている部分がずれる`);
    assert.equal(await app.count(".chips button[aria-current]", "3連単"), 1, `${race}で、賭式が変わる`);
  }

  // 推移のグラフは 12R にだけある。窓の幅が変わっても、グラフの高さの分でずれない
  await app.resize(700, SIZE.height);
  await app.click(".titles button", "出走表");
  const narrow = await top();
  for (const [key, race] of [["ArrowLeft", "11R "], ["ArrowRight", "12R "]] as const) {
    await app.press(key);
    await app.until("h3", race);
    await sleep(200);
    assert.ok(Math.abs((await top()) - narrow) <= 1, `幅を変えた後の${race}で、見ている部分がずれる: ${(await top()) - narrow}`);
  }
  await app.resize(SIZE.width, SIZE.height);

  // 端では動かない。文字を打つときとグラフを動かすときは、そちらに使う
  await app.press("ArrowRight");
  await app.until("h3", "12R ");
  for (const own of ["textarea", "figure.chart [tabindex]"]) {
    await app.js(`[...document.querySelectorAll(${JSON.stringify(own)})].find((e) => e.checkVisibility()).focus()`);
    await app.press("ArrowLeft");
    assert.equal(await app.count("h3", "12R "), 1, own);
  }
  // Alt と一緒に押すのは、画面を進むとき。進む先がなくても、グラフは動かさない
  const read = await app.text("figure.chart p");
  await app.press("ArrowRight", { alt: true });
  assert.equal(await app.text("figure.chart p"), read);
  await app.press("ArrowRight");
  assert.notEqual(await app.text("figure.chart p"), read);
  // ほかの画面で押しても、隠れているレースは動かない
  await app.click("button.tab", "本日の開催");
  await app.press("ArrowLeft");
  await app.click("button.tab", "開催・レース");
  await app.until("h3", "12R ");
  await app.click(".races button", "前のレース");
  await app.until("h3", "11R ");
  await app.click(".races button", "1R");
  await app.until(".races button:disabled", "前のレース");
});

const visible = (selector: string) => `[...document.querySelectorAll(${JSON.stringify(selector)})].filter((e) => e.checkVisibility())`;

test("レースの中の見出しへ、どれでもすぐに移れる", async () => {
  await openRace(12);
  const titles: string[] = await app.js(`${visible(".race h4, .race figcaption")}.map((e) => e.textContent)`);
  for (const title of ["結果", "周回ごとの順位", "払戻金", "オッズ", "選手のメモ", "近況", "メモ"]) assert.ok(titles.includes(title), title);
  assert.deepEqual(await app.js(`${visible(".titles button")}.map((e) => e.textContent)`), titles);
  /** 見出しの、固定した並びの下端からの距離と、画面の下端までの距離 */
  const place = (title: string): Promise<[number, number, number]> =>
    app.js(`(() => {
      const content = ${visible(".content")}[0], box = content.getBoundingClientRect();
      const title = ${visible(".race h4, .race figcaption")}.find((e) => e.textContent === ${JSON.stringify(title)}).getBoundingClientRect();
      const end = content.scrollHeight - content.clientHeight - content.scrollTop;
      return [title.top - Math.max(${visible(".bar")}[0].getBoundingClientRect().bottom, box.top), box.bottom - title.bottom, end];
    })()`);
  const check = async (title: string) => {
    // 「メモ」は「選手のメモ」にも含まれるので、同じ名前のものを押す
    await app.js(`${visible(".titles button")}.find((e) => e.textContent === ${JSON.stringify(title)}).click()`);
    const [above, below, end] = await place(title);
    assert.ok(above >= 0 && below >= 0, `${title} が見えない: ${above}, ${below}`);
    assert.ok(Math.abs(above - 8) <= 1 || end <= 1, `${title} が、並びのすぐ下にない: ${above}`);
    // 続けて Tab キーを押すと、移った先の中へ進む
    assert.equal(await app.js("document.activeElement.textContent"), title);
  };
  for (const title of titles.toReversed()) await check(title);
  // 並びを固定できない小さな窓でも、同じように移れる
  await app.resize(620, 500);
  for (const title of titles) {
    await app.js(`${visible(".content")}[0].scrollTop = 0`);
    await check(title);
  }
  await app.resize(SIZE.width, SIZE.height);
  // 賭式を替えると、推移の見出しも替わる
  for (const bet of ["3連複", "単勝"]) {
    await app.click(".chips button", bet);
    await app.until(".titles button", `${bet}オッズの推移`);
    await check(`${bet}オッズの推移`);
  }
  await app.click(".chips button", "一覧");
  assert.equal(await app.count(".titles"), 0);
});

test("前に見ていた画面へ、見ていた位置のまま戻り、また進める", async () => {
  const scroll = async (top: number) => {
    await app.js(`${visible(".content")}[0].scrollTop = ${top}`);
    return top;
  };
  const top = () => app.js(`Math.round(${visible(".content")}[0].scrollTop)`);
  /** 戻った先の中身が届いて、位置が決まるまで待つ */
  const settle = async (wanted: number, what: string) => {
    for (const end = Date.now() + 3000; Date.now() < end && Math.abs((await top()) - wanted) > 1; ) await sleep(50);
    await sleep(300);
    assert.ok(Math.abs((await top()) - wanted) <= 1, `${what}: ${await top()} と ${wanted}`);
  };
  const title = () => app.text(".content h2");

  await openDay(app, day);
  await app.until("table.lines");
  const list = await title();
  await app.click(".chips button", "12R");
  await app.until("h3", "12R ");
  await app.press("ArrowLeft");
  await app.until("h3", "11R ");
  const race = await scroll(700);
  await app.click("table.entries button.link");
  await app.until(".content h4", "戦績");
  const first = await title();
  const player = await scroll(500);
  await app.js(`${visible("aside button.item:not([aria-current])")}[3].click()`);
  await app.until(".content h4", "戦績");
  assert.notEqual(await title(), first);
  const second = await title();
  const last = await scroll(300);
  await app.click("button.tab", "検索");

  await app.click(".turns button", "戻る");
  assert.equal(await title(), second);
  await settle(last, "タブを替える前の選手");
  await app.press("ArrowLeft", { alt: true });
  await app.until(".content h2", first.split(" ")[0]);
  await settle(player, "前の選手");
  await app.side("back");
  await app.until("h3", "11R ");
  await settle(race, "レース");
  assert.ok(await app.count("button.tab[aria-current]", "開催・レース"));
  // 同じ日に何レース見ていても、1度で一覧に戻る
  await app.press("ArrowLeft", { alt: true });
  await app.until("table.lines");
  assert.equal(await title(), list);

  await app.press("ArrowRight", { alt: true });
  await app.until("h3", "11R ");
  await settle(race, "進んだレース");
  await app.side("forward");
  await app.until(".content h2", first.split(" ")[0]);
  await settle(player, "進んだ選手");
  // 人が動かし始めたら、位置を合わせ続けない
  await app.press("ArrowRight", { alt: true });
  await app.js(`window.dispatchEvent(new WheelEvent("wheel"))`);
  await sleep(300);
  await scroll(0);
  await sleep(300);
  assert.equal(await top(), 0);
  await app.click(".turns button", "進む");
  assert.ok(await app.count("button.tab[aria-current]", "検索"));
  assert.equal(await app.count(".turns button:disabled", "進む"), 1);
});

test("戻っても、書きかけのメモは残る。案内を開いている間は戻らない", async () => {
  await openRace(2);
  await app.fill("textarea", "戻る前に書いた");
  await app.js(`${visible("textarea")}[0].focus()`);
  await app.press("ArrowLeft", { alt: true });
  await app.until("table.lines");
  await openRace(2);
  assert.equal(await app.value("textarea"), "戻る前に書いた");
  await app.fill("textarea", "");
  await app.until("p", "入力すると自動で保存します");
  await app.click("header button.link");
  await app.until("dialog[open]");
  await app.press("ArrowLeft", { alt: true });
  await app.click("dialog[open] button", "閉じる");
  await app.until("h3", "2R ");
});

test("メモは、打った分だけすぐに保存される。画面を読み直すキーとメニューは効かない", async () => {
  await openRace(2);
  const saved = () =>
    app.js(`window.__TAURI_INTERNALS__.invoke("race", { place: 3, date: "${day}", raceNo: 2 }).then((r) => r.memo)`);
  // 手が止まるのを待つ前に、もう保存されている
  await app.js(`{
    const e = ${visible("textarea")}[0];
    for (const text of ["途", "途中", "途中まで"]) {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(e, text);
      e.dispatchEvent(new Event("input", { bubbles: true }));
    }
  }`);
  const end = Date.now() + 600;
  while ((await saved()) !== "途中まで" && Date.now() < end) await sleep(20);
  assert.equal(await saved(), "途中まで");
  assert.equal(await app.count("p", "入力中"), 1, "手が止まるのを待ってからでは遅い");

  // 止めなかったものは、ここまで届く
  await app.js(`{
    window.stopped = {};
    for (const type of ["keydown", "contextmenu"]) {
      window.addEventListener(type, (e) => (window.stopped[e.key ?? e.target.tagName] = e.defaultPrevented));
    }
  }`);
  const send = (selector: string, event: string) => app.js(`${visible(selector)}[0].dispatchEvent(${event})`);
  for (const key of ["F5", "r", "f"]) await send("textarea", `new KeyboardEvent("keydown", { key: "${key}", ctrlKey: true, bubbles: true, cancelable: true })`);
  for (const at of ["textarea", ".content h3"]) await send(at, `new MouseEvent("contextmenu", { bubbles: true, cancelable: true })`);
  assert.deepEqual(await app.js("window.stopped"), { F5: true, r: true, f: false, TEXTAREA: false, H3: true });

  await app.fill("textarea", "");
  await app.until("p", "入力すると自動で保存します");
  assert.equal(await saved(), null);
});

test("文字の大きさは、キーでも設定でも変わる", async () => {
  const width = () => app.js("innerWidth");
  const at = async (percent: number) => {
    const wanted = (SIZE.width * 100) / percent;
    for (const end = Date.now() + 3000; Date.now() < end && Math.abs((await width()) - wanted) > 1; ) await sleep(50);
    assert.ok(Math.abs((await width()) - wanted) <= 1, `${percent}% で、幅が ${await width()}`);
    assert.equal(await app.value("select[aria-label='文字の大きさ']"), String(percent));
  };
  await app.click("button.tab", "設定");
  await app.until("select[aria-label='文字の大きさ']:enabled");
  await at(100);
  // ＋ は、日本語のキーボードでは「;」のキーにある
  await app.press(";", { ctrl: true, keyCode: 187 });
  await at(110);
  await app.press("+", { ctrl: true, keyCode: 107 });
  await app.press("+", { ctrl: true, keyCode: 107 });
  await at(150);
  for (let i = 0; i < 3; i++) await app.press("+", { ctrl: true, keyCode: 187 });
  await at(175);
  await app.press("-", { ctrl: true, keyCode: 189 });
  await at(150);
  await app.press("0", { ctrl: true, keyCode: 48 });
  await at(100);
  await app.press("-", { keyCode: 189 });
  await at(100);
  await app.fill("select[aria-label='文字の大きさ']", "80");
  await at(80);
  await app.press("-", { ctrl: true, keyCode: 189 });
  await at(80);
  await app.press("0", { ctrl: true, keyCode: 96 });
  await at(100);
  await app.fill("select[aria-label='文字の大きさ']", "125");
  await at(125);
  assert.equal((await app.js(`window.__TAURI_INTERNALS__.invoke("text_size")`)).percent, 125);
  await app.press("0", { ctrl: true, keyCode: 48 });
  await at(100);
});

test("公式の結果のページは、結果のあるレースだけで開ける", async () => {
  // 押すと普段のブラウザが開くので、ここでは出ているかだけを見る
  await openRace(12);
  assert.equal(await app.count("button", "公式の結果のページを開く"), 1);
  await app.click("button.tab", "本日の開催");
  await app.click("article.card button", "レースを見る");
  await app.until("p", "結果はまだありません。");
  assert.equal(await app.count("button", "公式の結果のページを開く"), 0);
});

test("事故と欠車が分かる", async () => {
  await openRace(5);
  await app.until("table.results", "落車");
  const notes = (await app.cells("table.results")).map((r) => [r[0], r[8]]);
  assert.deepEqual(notes.slice(5), [["6", ""], ["-", "他落"], ["-", "落車"]]);
  await openRace(7);
  await app.until("table.entries", "(欠車)");
  assert.equal(await app.count("table.entries tr.absent"), 1);
});

test("不成立のレースは、着順も払戻も出さず、成績にも数えない", async () => {
  const before = new Date(Date.parse(day) - 86_400_000).toISOString().slice(0, 10);
  const { raceResult } = readRaw(demo.db, `result/3/${before}/6`);
  const hurt = raceResult.find((r: any) => r.accidentName === "他落");
  await openDay(app, before, "2日目");
  // 1日のまとめ
  const line = (await app.cells("table.lines")).find((r) => r[0] === "6R")!;
  assert.deepEqual(line.slice(3), ["不成立"]);
  await app.click(".chips button", "6R");
  await app.until("[role=status]", "このレースは不成立です。");
  assert.match(await app.text("p.weather"), /^場の天候: /, "後の日に取った値に、取った時刻を付けない");
  const notes = (await app.cells("table.results")).map((r) => [r[0], r[8]]);
  assert.deepEqual(notes, raceResult.map((r: any) => ["-", r.accidentName ?? ""]));
  assert.equal(await app.count("table.payouts"), 0);
  assert.equal(await app.count("figcaption", "周回ごとの順位"), 0);
  assert.equal(await app.count("table.entries tr.absent"), 0, "全員に付いた印は、欠車とみなさない");
  await app.until("p", "不成立になったレースのオッズは、公式サイトからも消えています。");
  // 選手の戦績
  await app.click("table.results button", name(hurt.playerName));
  await app.until("table.history", "他落(不成立)");
  await app.click("button.tab", "レース");
});

test("先頭でゴールしても着のない車は、そのわけが周回の図の下に出る", async () => {
  await openRace(6);
  await app.until("table.results", "内突");
  const { raceResult, grandNoteList } = readRaw(demo.db, `result/3/${day}/6`);
  const last = grandNoteList.toSorted((a: any, b: any) => b.lapNo - a.lapNo)[0];
  const first = last.rankList.find((r: any) => r.rank === 1).carNo;
  assert.equal(String(raceResult.find((r: any) => r.accidentName === "内突").carNo), first);
  assert.ok((await app.text("figure.chart")).includes(`${first} 号車は 1位でゴールしましたが、着はありません(内突)。`));
});

test("スタートの反則、戒告、再試走を言葉で出す", async () => {
  await openRace(8);
  await app.until("table.results", "フライング");
  const notes = new Map((await app.cells("table.results")).map((r) => [r[1], r[8]]));
  assert.deepEqual([2, 3, 4, 5, 6].map((car) => notes.get(`${car}`)), [
    "再試走",
    "フライング",
    "競走戒告",
    "スタート戒告",
    "",
  ]);
  const trials = (await app.cells("table.entries")).map((r) => r.find((cell) => cell.startsWith("再")));
  assert.deepEqual(trials.map(Boolean), [1, 2, 3, 4, 5, 6, 7, 8].map((car) => car === 2));
  await openRace(12);
});

test("オッズの欠けた日とまだ集めていない日を、古い順の一覧から見つけられる", async () => {
  // 開催があったと分かる日。集めた出走表の過去成績と、最近の開催の一覧から
  const held = new Set<string>();
  for (const [, body] of readAll(demo.db, "program/%")) {
    for (const value of Object.values<any>(body).flatMap((list) => Object.values<any>(list ?? {}))) {
      for (const r of Array.isArray(value) ? value : (value?.raceList ?? [])) held.add(`${r.raceDate}/${r.placeCode}`);
    }
  }
  for (const [, meetings] of readAll(demo.db, "hold/recent/%")) {
    for (const m of meetings) for (const r of m.raceList) held.add(`${r.raceDate}/${m.placeCode}`);
  }
  const odds = new Map<string, number>();
  for (const key of new Set(readAll(demo.db, "odds/%").map(([resource]) => resource))) {
    const [, place, date] = key.split("/");
    odds.set(`${date}/${place}`, (odds.get(`${date}/${place}`) ?? 0) + 1);
  }
  /** 今日から `within` 日前までの、オッズの足りない日 */
  const missing = (within: number) => {
    const oldest = new Date(Date.parse(day) - (within - 1) * 86_400_000).toISOString().slice(0, 10);
    return [...held]
      .filter((key) => key.slice(0, 10) >= oldest && key.slice(0, 10) <= day && odds.get(key) !== 12)
      .sort()
      .map((key) => {
        const [date = "", place] = key.split("/");
        const [, month, dayOfMonth] = date.split("-").map(Number);
        return [PLACES.get(Number(place)), `${month}/${dayOfMonth}`, odds.has(key) ? `オッズ ${odds.get(key)}/12R` : "未収集"];
      });
  };
  const expected = missing(31);
  assert.ok(expected.length > 5 && expected.length <= 20, `${expected.length} 日`);

  // 初めは日の数だけ。開くと、次からも開いている
  await app.click("button.tab", "開催・レース");
  await app.until(".gaps button[aria-expanded=false]", `足りない日 オッズ ${expected.length} 日、結果 1 日`);
  assert.equal(await app.count(".gaps button.item"), 0);
  await app.click(".gaps button", "足りない日");
  await app.until(".missing-odds h3", `オッズが足りない日 ${expected.length} 日(古い順)`);
  assert.equal(await app.count(".missing-odds button", `${expected.length} 日分をまとめて集める`), 1);
  assert.equal(await app.count(".missing-odds button.item"), 5);
  await app.click(".missing-odds button", `ほかの ${expected.length - 5} 日も出す`);
  const shown = (): Promise<string[][]> =>
    app.js(
      `[...document.querySelectorAll(".missing-odds button.item")].map((b) => [...b.children].map((c) => c.textContent.replace(/\\(.*/, "")))`,
    );
  assert.deepEqual(await shown(), expected);

  // 範囲を広げると、もっと前の日も並ぶ
  const [wider, every] = [missing(60), missing(1e4)];
  assert.ok(expected.length < wider.length && wider.length < every.length, `${wider.length} 日と ${every.length} 日`);
  await app.until(".missing-odds p", `これより前にも ${every.length - expected.length} 日あります。`);
  await app.fill(".missing-odds select", "60");
  await app.until(".missing-odds h3", `オッズが足りない日 ${wider.length} 日(古い順)`);
  assert.deepEqual(await shown(), wider);
  await app.until(".missing-odds p", `これより前にも ${every.length - wider.length} 日あります。`);
  await app.fill(".missing-odds select", "");
  await app.until(".missing-odds h3", `オッズが足りない日 ${every.length} 日(古い順)`);
  assert.deepEqual(await shown(), every);
  await app.until(".missing-odds button", `古い 20 日分をまとめて集める`);
  await app.until(".missing-odds p", "70 日より前のオッズが取れるかは、まだ確かめていません。");
  assert.equal(await app.count(".missing-odds p", "これより前にも"), 0);
  await app.fill(".missing-odds select", "31");
  await app.until(".missing-odds h3", `オッズが足りない日 ${expected.length} 日(古い順)`);

  // まだ何も集めていない日も、開けば集めるボタンがある
  await app.click(".missing-odds button", "未収集");
  await app.until(".content button", "この日の足りない分を集める");
  assert.equal(await app.count(".content table"), 0);
  await app.click(".missing-odds button", "オッズ 9/12R");
  await app.until(".content", "オッズが 3 レース分足りません。");
  await app.click(".missing-odds button", "古い日だけにする");
  assert.equal(await app.count(".missing-odds button.item"), 5);
});

test("途中の結果のままの日を、一覧の先で見つけられる", async () => {
  // 着があるのにタイムのない結果
  const partial = readAll(demo.db, "result/%")
    .filter(([, { raceResult }]) => raceResult.some((r: any) => r.order >= 1 && r.order <= 8 && !r.raceTime))
    .map(([resource]) => resource.split("/").slice(1));
  assert.equal(partial.length, 1);
  const [place, date, no] = partial[0] as [string, string, string];
  await app.click("button.tab", "開催・レース");
  await app.until(".gaps button", "足りない日");
  if (await app.count(".gaps button[aria-expanded=false]", "足りない日")) await app.click(".gaps button", "足りない日");
  await app.until(".gaps h3", "結果が足りない日 1 日");
  assert.equal(await app.count(".gaps button.item", "結果 11/12R"), 1);
  await app.click(".gaps button", "足りない日");
  await app.until(".gaps button[aria-expanded=false]", "足りない日");
  assert.equal(await app.count(".gaps button.item"), 0);
  await app.click(".gaps button", "足りない日");
  await app.click(".gaps button.item", "結果 11/12R");
  await app.until(".content h2", `${PLACES.get(Number(place))} ${dayLabel(date, true)}`);
  await app.until(".content", `途中の結果は ${no}R です。`);
  await app.click(".chips button", `${no}R`);
  await app.until(".content", "途中の結果です。");
});

test("メモは、書いたレースに残る", async () => {
  await openRace(1);
  await app.fill("textarea", "画面のテスト\n２着まで Close");
  await app.until("p", "保存しました");
  await app.until(".chips button:has(.memo-mark)", "1R");
  await openRace(12);
  assert.match(await app.value("textarea"), /追い上げ/);
  await openRace(1);
  assert.equal(await app.value("textarea"), "画面のテスト\n２着まで Close");
});

test("メモの言葉で探して、そのレースと選手を開ける", async () => {
  await app.click("button.tab", "検索");
  await app.click(".kinds button", "メモ");
  await app.until("h3", "レースのメモ 3 件");
  await app.until("h3", "選手のメモ 1 件");
  // 全角と半角、大文字と小文字は区別しない。言葉はすべて入っていること
  await app.fill("input[aria-label='メモを探す']", "close 2着");
  await app.until("h3", "レースのメモ 1 件");
  await app.click("table.race-memos button.link");
  await app.until("h3", "1R ");
  assert.equal(await app.value("textarea"), "画面のテスト\n２着まで Close");

  await app.click("button.tab", "検索");
  await app.fill("input[aria-label='メモを探す']", "ナイター");
  await app.until("p", "この言葉の入ったメモはありません。");
  await app.fill("input[aria-label='メモを探す']", "はんで 斑");
  await app.click("table.player-memos button.link");
  assert.match(await app.value(".content textarea"), /^ハンデが重くても/);
});

test("お気に入りと選手のメモが、その選手のレースに出る", async () => {
  await openRace(12);
  const { raceResult } = readRaw(demo.db, `result/3/${day}/12`);
  const top3 = raceResult.slice(0, 3).map((r: any) => r.carNo).sort();
  const starred = async () =>
    (await app.cells("table.entries")).filter((r) => r[1]!.startsWith("★")).map((r) => Number(r[0]));
  assert.deepEqual(await starred(), top3);
  const [winner] = raceResult;
  assert.deepEqual(await app.cells("table.player-notes"), [
    [`${winner.carNo}`, name(winner.playerName), "ハンデが重くても、後半に伸びてくる。\n斑の日はまだ見ていない。"],
  ]);

  // 出走表で付けると、節のまとめにも付く
  const other = raceResult[5];
  const star = (pressed: boolean) => `button.star[aria-pressed="${pressed}"][aria-label^="${name(other.playerName)}を"]`;
  await app.click(`table.entries ${star(false)}`);
  await app.until(`table.entries ${star(true)}`);
  assert.deepEqual(await starred(), [...top3, other.carNo].sort());
  await app.click("button.toggle", "節のまとめ");
  await app.until("table.meeting tbody tr");
  assert.equal(await app.count("table.meeting button.star[aria-pressed='true']"), 4);
  await app.click(`table.meeting ${star(true)}`);
  await app.until(`table.meeting ${star(false)}`);
  await openRace(12);
  assert.deepEqual(await starred(), top3);

  await openRace(11);
  assert.equal(await app.count("table.player-notes"), readRaw(demo.db, `program/3/${day}/11`).playerList.some((p: any) => p.playerCode === winner.playerCode) ? 1 : 0);
});

test("結果から選手を開き、お気に入りで絞れる", async () => {
  await openRace(12);
  const [winner] = readRaw(demo.db, `result/3/${day}/12`).raceResult;
  await app.click("table.results button", name(winner.playerName));
  await app.until(".content h2", name(winner.playerName));
  await app.until(".content h4", "通算成績");
  await app.until("figure.chart", "着順の推移");
  await app.until("aside p", "96 人");
  await app.click("aside .check input");
  await app.until("aside p", "3 人");
  await app.click("aside .check input");
  await app.until("aside p", "96 人");
});

test("選手の一覧を、所属と、最も新しい出走表のランクで絞れる", async () => {
  const ranks = new Map<string, { race: string; rank: string }>();
  for (const [resource, { playerList }] of readAll(demo.db, "program/%")) {
    const [, place, date, no = ""] = resource.split("/");
    const race = `${date}/${place}/${no.padStart(2, "0")}`;
    for (const p of playerList) if (race > (ranks.get(p.playerCode)?.race ?? "")) ranks.set(p.playerCode, { race, rank: p.rank });
  }
  const expected = readRaw(demo.db, "players")
    .flatMap((group: any) => group.playerList)
    .map((p: any) => ({ code: p.playerCode, home: PLACES.get(p.placeCode)!, rank: ranks.get(p.playerCode)?.rank ?? "" }))
    .filter((p: any) => p.home === "伊勢崎");
  const shown = (): Promise<string[]> =>
    app.js(`[...document.querySelectorAll("aside .player button.item")].map((b) => b.children[0].textContent + " " + b.children[2].textContent)`);
  const lines = (list: any[], left: string) => list.map((p) => `${p[left]} ${p.home}`);

  await app.click("button.tab", "選手");
  await app.fill("select[aria-label='所属']", "3");
  await app.until("aside p", `${expected.length} 人`);
  assert.deepEqual(await shown(), lines(expected, "code"));
  await app.fill("select[aria-label='ランク']", "S");
  await app.until("aside p", "最も新しい出走表のランクの順です");
  const number = (p: any) => Number(p.rank.split("-")[1]);
  const top = expected.filter((p: any) => p.rank.startsWith("S-")).sort((a: any, b: any) => number(a) - number(b));
  assert.ok(top.length > 1 && top.length < expected.length);
  assert.deepEqual(await shown(), lines(top, "rank"));
  for (const label of ["所属", "ランク"]) await app.fill(`select[aria-label='${label}']`, "");
  await app.until("aside p", "96 人");
});

test("選手の成績は、絞っても戦績の行と合い、レース運びは保存した応答と同じ", async () => {
  await openRace(12);
  const [winner] = readRaw(demo.db, `result/3/${day}/12`).raceResult;
  const code: string = winner.playerCode;
  await app.click("table.results button", name(winner.playerName));
  await app.until(".content h4", "レース運び");

  const runs = runsOf(code);
  const mean = (values: number[]) => values.reduce((sum, v) => sum + v, 0) / values.length;
  const paced = [...runs.values()].filter((r) => r.counted && r.ranks?.length);
  const handicaps = [...new Set(paced.map((r) => r.handicap!))].sort((a, b) => a - b);
  assert.ok(handicaps.length > 1, "ハンデで分けて比べられるデータがない");
  const expected = handicaps.map((handicap) => {
    const rows = paced.filter((r) => r.handicap === handicap);
    const gain = mean(rows.filter((r) => r.full).map((r) => r.ranks![0]! - r.ranks!.at(-1)!)).toFixed(1);
    const laps = rows.flatMap((r) => (r.full ? r.ranks!.slice(0, -1) : r.ranks!));
    const led = laps.filter((rank) => rank === 1).length;
    const first = mean(rows.map((r) => r.ranks![0]!)).toFixed(1);
    return [`${handicap}m`, `${rows.length}`, first, Number(gain) > 0 ? `+${gain}` : gain, `${led} / ${laps.length}`];
  });
  assert.deepEqual(await app.cells("table.pace"), expected);

  /** 成績の「出走」と、欠車と不成立を除いた戦績の行の数が、どちらも `test` に合う走の数になる */
  const check = async (label: string, test: (run: Run) => boolean) => {
    const want = [...runs.values()].filter((r) => r.counted && test(r)).length;
    assert.ok(want > 0, `${label} で絞れるデータがない`);
    const stats = async () => Number((await app.text(".content dl.facts dd")).split("\n")[0]);
    for (let i = 0; i < 100 && (await stats()) !== want; i++) await app.js("new Promise((done) => setTimeout(done, 50))");
    assert.equal(await stats(), want, `${label} の出走`);
    const rows = await app.cells("table.history");
    assert.equal(rows.filter((r) => !r[3]!.includes("不成立") && !r[3]!.startsWith("欠")).length, want, `${label} の戦績`);
    return want;
  };
  const all = await check("条件なし", () => true);
  // いちばん新しい走の前の日まで
  const before = [...runs.values()].map((r) => r.date).filter((date) => date < day).sort().at(-1)!;
  const cases: [label: string, value: string, test: (run: Run) => boolean][] = [
    ["戦績のハンデ", `${handicaps[0]}`, (r) => r.handicap === handicaps[0]],
    ["戦績の場", "3", (r) => r.place === 3],
    ["戦績の走路状態", "0", (r) => r.track === 0],
    ["戦績の開始日", day, (r) => r.date >= day],
    ["戦績の終了日", before, (r) => r.date <= before],
  ];
  for (const [label, value, test] of cases) {
    await app.fill(`[aria-label='${label}']`, value);
    const found = await check(label, test);
    assert.ok(found < all, `${label} で減らない`);
    await app.click(".filter button", "条件を消す");
    await check("条件を消した後", () => true);
  }
});

test("タイムの推移は、選んだ走路の走だけを並べ、どの走の値も読める", async () => {
  await openRace(12);
  const [winner] = readRaw(demo.db, `result/3/${day}/12`).raceResult;
  await app.click("table.results button", name(winner.playerName));
  const runs = [...runsOf(winner.playerCode).values()].sort((a, b) => a.date.localeCompare(b.date)).slice(-50);
  const marks = async () => [await app.count(".plot circle"), await app.count(".plot .miss")];
  const check = async (label: "試走タイム" | "競走タイム" | "ST", track: number | null) => {
    await app.until("figure.chart figcaption", `${label}の推移(直近 ${runs.length} 走`);
    const placed = runs.filter((r) => r.counted && (track === null || r.track === track) && r.times[label] > 0);
    assert.ok(placed.length > 1 && (track === null || placed.length < runs.length), `${label} を比べられるデータがない`);
    for (let i = 0; i < 100 && (await marks())[0] !== placed.length; i++) await sleep(50);
    assert.deepEqual(await marks(), [placed.length, runs.length - placed.length], label);
    // 同じ走路だけを比べる線は切らず、ほかは値のない走で切る
    const starts = runs.filter((r, i) => placed.includes(r) && !(i > 0 && placed.includes(runs[i - 1]!))).length;
    const line = await app.js(`[...document.querySelectorAll(".plot .line")].find((e) => e.checkVisibility()).getAttribute("d")`);
    assert.equal(line.split("M").length - 1, track === null ? starts : 1, `${label} の線`);
    if (track !== null) assert.ok(starts > 1, "ほかの走路の走をまたぐ所がない");
  };
  await app.until("figure.chart figcaption", "着順の推移");
  await app.click("figure.chart .chips button", "ST");
  await check("ST", null);
  await app.click("figure.chart .chips button", "競走タイム");
  await check("競走タイム", 0);
  await app.click("figure.chart .chips button", "試走タイム");
  await check("試走タイム", 0);

  // 線につながない走も、矢印キーで値を読める
  await app.js(`[...document.querySelectorAll("figure.chart svg")].find((e) => e.checkVisibility()).focus()`);
  const back = runs.toReversed().findIndex((r) => r.track !== 0 && r.times.試走タイム > 0);
  assert.ok(back >= 0, "良走路でない走がない");
  for (let i = 0; i < back; i++) await app.press("ArrowLeft");
  const run = runs.at(-1 - back)!;
  await app.until("figure.chart .tooltip", run.times.試走タイム.toFixed(2));
  await app.until("figure.chart .tooltip", dayLabel(run.date, true));

  // 走路状態で絞ると、その走路の走をつなぐ
  const wet = runs.filter((r) => r.track === 1);
  await app.fill("[aria-label='戦績の走路状態']", "1");
  await app.until("figure.chart p", "「湿」の走だけです");
  assert.ok(wet.length > 0);
  await app.click(".filter button", "条件を消す");
  await app.until("figure.chart p", "「良」の走だけです");
  await app.click("figure.chart .chips button", "着順");
});

test("戦績のうち、まだ集めていないレースの数と、送る件数が分かる", async () => {
  await openRace(12);
  const [winner] = readRaw(demo.db, `result/3/${day}/12`).raceResult;
  await app.click("table.results button", name(winner.playerName));
  const collected = new Set(readAll(demo.db, "result/%").map(([resource]) => resource.replace("result/", "")));
  const missing = (test: (date: string) => boolean) =>
    [...runsOf(winner.playerCode)].filter(([race, run]) => !collected.has(race) && test(run.date)).length;
  const check = async (races: number) => {
    const sent = Math.min(races, 30);
    const label = races > 30 ? `まだ集めていない ${races} レースのうち、新しい 30 レースを集める` : `まだ集めていない ${races} レースを集める`;
    await app.until(".content button", label);
    await app.until(".content p", `最大で約 ${sent * 4} 件を送ります`);
  };
  const all = missing(() => true);
  await check(all);
  // 期間で絞ると、その中だけを集める
  const dates = [...runsOf(winner.playerCode)].filter(([race]) => !collected.has(race)).map(([, run]) => run.date).sort();
  const from = dates.at(-3)!;
  assert.ok(missing((date) => date >= from) < all);
  await app.fill("[aria-label='戦績の開始日']", from);
  await check(missing((date) => date >= from));
  await app.fill("[aria-label='戦績の開始日']", day);
  await app.until(".content h4", "戦績");
  for (let i = 0; i < 100 && (await app.count(".content button", "まだ集めていない")); i++) await sleep(50);
  assert.equal(await app.count(".content button", "まだ集めていない"), 0, "集め終えた日だけなら、ボタンは出ない");
  await app.click(".filter button", "条件を消す");
  await check(all);
});

test("2人の比較は、保存した応答から数えた回数と同じ", async () => {
  await openRace(12);
  // いちばん多く同じレースに乗った2人を、対戦成績の表から開く
  const players: { code: string; name: string; runs: Map<string, Run> }[] = readRaw(demo.db, `program/3/${day}/12`).playerList.map(
    (p: any) => ({ code: p.playerCode, name: name(p.playerName), runs: runsOf(p.playerCode) }),
  );
  const shared = (pair: typeof players, test: (run: Run) => boolean) => {
    const [mine, theirs] = pair.map((p) => new Map([...p.runs].filter(([, r]) => r.counted && test(r))));
    return [...mine!].filter(([race]) => theirs!.has(race)).map(([race, r]) => [race, r.order, theirs!.get(race)!.order] as const);
  };
  const pairs = players.flatMap((a, row) => players.flatMap((b, column) => (a === b ? [] : [{ pair: [a, b], row, column }])));
  const { pair, row, column } = pairs.toSorted((a, b) => shared(b.pair, () => true).length - shared(a.pair, () => true).length)[0]!;
  await app.js(`{
    const table = [...document.querySelectorAll("table.versus")].find((e) => e.checkVisibility());
    table.tBodies[0].rows[${row}].cells[${column + 2}].querySelector("button").click();
  }`);
  await app.until(".content h2", `${pair[0]!.name} と ${pair[1]!.name}`);

  const check = async (test: (run: Run) => boolean, two = pair) => {
    const met = shared(two, test);
    const finished = met.filter(([, a, b]) => a && b) as [string, number, number][];
    const [ahead, behind] = [finished.filter(([, a, b]) => a < b).length, finished.filter(([, a, b]) => a > b).length];
    await app.until(
      ".content p",
      met.length === 0 ? "この条件に合う、同じレースはありません。" : `${met.length} 走のうち、2人とも完走したのは ${finished.length} 走です。先着は ${two[0]!.name} が ${ahead} 回、${two[1]!.name} が ${behind} 回`,
    );
    const counted = two.map((p) => [...p.runs.values()].filter((r) => r.counted && test(r)));
    assert.deepEqual((await app.cells("table.compare"))[0], ["出走", ...counted.map((runs) => `${runs.length}`)]);
    assert.equal((await app.cells("table.met")).length, met.length);
    // 走路状態ごとに、2人を上下に並べる。片方だけが走った状態も出す
    const tracks = [...new Set(counted.flat().map((r) => r.track))].sort((a, b) => a - b);
    assert.deepEqual(
      (await app.cells("table.tracks")).map((r) => r.slice(-9, -7)),
      tracks.flatMap((track) => two.map((p, i) => [p.name, `${counted[i]!.filter((r) => r.track === track).length}`])),
    );
    return met.length;
  };
  const all = await check(() => true);
  await app.fill("[aria-label='戦績の場']", "3");
  assert.ok((await check((r) => r.place === 3)) < all, "場で減らない");
  await app.click(".filter button", "条件を消す");
  await check(() => true);

  // 一覧で選ぶと相手が替わり、名前を押すと1人の画面に戻る
  const has = (p: (typeof players)[number], handicap: number) =>
    [...p.runs.values()].some((r) => r.counted && r.handicap === handicap);
  const { other, handicap } = players
    .filter((p) => !pair.includes(p))
    .flatMap((other) => [0, 10, 20, 30].map((handicap) => ({ other, handicap })))
    .find(({ other, handicap }) => has(other, handicap) !== has(pair[0]!, handicap))!;
  await app.click("aside button.item", other.name);
  await app.until(".content h2", `${pair[0]!.name} と ${other.name}`);
  // 片方だけが付いたことのあるハンデに絞ると、もう片方は 0 走になる
  await app.fill("[aria-label='戦績のハンデ']", `${handicap}`);
  assert.equal(await check((r) => r.handicap === handicap, [pair[0]!, other]), 0);
  // ほかの画面へ行って戻っても、選び直した2人のまま
  await app.click("button.tab", "本日の開催");
  await app.click("button.tab", "選手");
  await app.until(".content h2", `${pair[0]!.name} と ${other.name}`);
  await app.click("table.compare button", pair[0]!.name);
  await app.until("button", "ほかの選手と比べる");
  await app.click(".content button", "ほかの選手と比べる");
  await app.click(".content [role='status'] button", "やめる");
  await app.click("aside button.item", other.name);
  await app.until("button", "ほかの選手と比べる");
  assert.equal(await app.text(".content h2").then((title) => title.startsWith(other.name)), true);
  await app.click(".content button", "ほかの選手と比べる");
  await app.click("aside button.item", pair[1]!.name);
  await app.until(".content h2", `${other.name} と ${pair[1]!.name}`);
  await app.click("button", "比べるのをやめる");
  await app.until("button", "ほかの選手と比べる");
});

test("検索で見つけたレースを開ける", async () => {
  await app.click("button.tab", "検索");
  await app.click(".kinds button", "レース");
  await app.fill("input[aria-label='開始日']", day);
  await app.fill("select[aria-label='着順の下']", "1");
  await app.click("button.primary", "検索");
  await app.until("p", "12 件");
  await app.click("table.found button.link");
  await app.until(".content h2", "伊勢崎");
});

test("検索の条件ごとの件数は、保存した応答から数えた数と同じ", async () => {
  const results = readAll(demo.db, "result/%").map(([resource, { raceResult, warningPlayerList }]) => {
    const race = resource.slice("result/".length);
    const warned = warningPlayerList.map((p: any) => p.carNo);
    const rows: any[] = raceResult.map((r: any) => ({ ...r, warned: warned.includes(r.carNo) }));
    return { race, info: readRaw(demo.db, `info/${race}`), rows };
  });
  const invoke = (command: string, args: object) =>
    app.js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
  const favorites = (await invoke("players", { filter: { favorites: true } })).players.map((p: any) => p.code);
  const memos = (await invoke("memos", { words: "" })).races.map((m: any) => `${m.place}/${m.date}/${m.raceNo}`);
  type Race = (typeof results)[number];
  const count = (test: (race: Race) => boolean, row: (row: any) => boolean = () => true) => {
    const rows = results.filter(test).map((r) => r.rows.filter(row).length);
    return { runs: rows.reduce((sum, n) => sum + n, 0), races: rows.filter((n) => n > 0).length };
  };

  const control = async (text: string) =>
    app.js(`(() => {
      document.querySelectorAll("[data-test]").forEach((e) => e.removeAttribute("data-test"));
      const label = [...document.querySelectorAll("form label")].find((e) => e.textContent.trim().startsWith(${JSON.stringify(text)}));
      label.querySelector("input, select").setAttribute("data-test", "");
    })()`);
  // 良でない日。何の日かは、架空の開催を作る乱数で決まる
  const track = results.map((r) => r.info.raceSituationCode).find((code) => code !== 0);
  const cases: [label: string, value: string | true, expected: ReturnType<typeof count>][] = [
    ["お気に入りの選手", true, count(() => true, (r) => favorites.includes(r.playerCode))],
    ["メモのあるレース", true, count((r) => memos.includes(r.race))],
    ["距離", "4100", count((r) => r.info.distance === 4100)],
    ["ナイター", "ミッドナイト", count((r) => r.info.nighterName === "ミッドナイト")],
    ["レース名", "杯 決勝", count((r) => r.info.raceName.includes("杯") && r.info.raceName.includes("決勝"))],
    ["車番", "4", count(() => true, (r) => r.carNo === 4)],
    ["ハンデ", "20", count(() => true, (r) => r.handicap === 20)],
    ["走路状態", `${track}`, count((r) => r.info.raceSituationCode === track)],
    ["事故・反則", "fall", count(() => true, (r) => /落/.test(r.accidentName ?? ""))],
    ["事故・反則", "accident", count(() => true, (r) => !!r.accidentName && !/落|欠/.test(r.accidentName))],
    ["事故・反則", "absent", count(() => true, (r) => r.accidentName === "欠責")],
    ["事故・反則", "flying", count(() => true, (r) => r.foulCode === "F")],
    ["事故・反則", "startFoul", count(() => true, (r) => r.foulCode === "W")],
    ["事故・反則", "warned", count(() => true, (r) => r.warned)],
    ["事故・反則", "retrial", count(() => true, (r) => r.traialRetryCode === 1)],
  ];
  await app.click("button.tab", "検索");
  await app.click(".kinds button", "レース");
  const total = count(() => true);
  for (const [text, value, expected] of cases) {
    assert.ok(expected.runs > 0 && expected.runs < total.runs, `${text} で絞れるデータがない`);
    await app.click("button", "条件を消す");
    await control(text);
    if (value === true) await app.click("[data-test]");
    else await app.fill("[data-test]", value);
    await app.click("button.primary", "検索");
    await app.until("p", `${expected.runs} 件`);
    assert.equal((await app.cells("table.found")).length, expected.runs, text);
    await app.click(".chips button", "1レースずつ");
    await app.until("table.lines");
    assert.equal((await app.cells("table.lines")).length, expected.races, text);
    await app.click(".chips button", "1走ずつ");
    await app.until("table.found");
  }
});

test("払戻で探すと、1レース1行で、当たった払戻が出る", async () => {
  const bets: Record<string, string> = { tns: "単勝", fns: "複勝", rtw: "2連単", rfw: "2連複", rt3: "3連単", rf3: "3連複", wid: "ワイド" };
  const expected = new Map<string, string[]>();
  for (const [resource, { refundInfo }] of readAll(demo.db, "result/%")) {
    const paid = Object.entries(bets).flatMap(([bet, label]) =>
      refundInfo[bet].list
        .filter((p: any) => p.refund >= 20000)
        .map((p: any) => {
          const cars = [p.carNo, p["1thCarNo"], p["2thCarNo"], p["3thCarNo"]].filter((car) => car);
          return `${label} ${cars.join(bet === "rtw" || bet === "rt3" ? " → " : " - ")} ${p.refund.toLocaleString()}円 ${p.pop}番人気`;
        }),
    );
    const [, place, date = "", no] = resource.split("/");
    const [year, month, dayOfMonth] = date.split("-").map(Number);
    if (paid.length > 0) expected.set(`${year}/${month}/${dayOfMonth} ${PLACES.get(Number(place))} ${no}R`, paid);
  }
  assert.ok(expected.size > 1);

  await app.click("button.tab", "検索");
  await app.click("button", "条件を消す");
  await app.fill("input[aria-label='最低の払戻額']", "20000");
  await app.click("button.primary", "検索");
  await app.click(".chips button", "1レースずつ");
  await app.until("p", `${expected.size} 件`);
  const shown = (await app.cells("table.lines")).map((r) => [
    `${r[0]!.replace(/\(.*/, "")} ${r[1]} ${r[2]}`,
    r.at(-1)!.split("\n").map(name).filter((line) => line !== "途中の結果"),
  ]);
  assert.deepEqual(Object.fromEntries(shown), Object.fromEntries(expected));
  await app.click("table.lines tbody tr td");
  await app.until("button.tab[aria-current]", "開催・レース");
  await app.until("h3", `${shown[0]![0]!.toString().split(" ").at(-1)} `);
});

test("設定は、続けて切り替えても、どちらも残る", async () => {
  const settings = () => app.js(`window.__TAURI_INTERNALS__.invoke("settings")`);
  const toggle = `document.querySelectorAll("section.narrow label.check input").forEach((e) => e.checkVisibility() && e.click())`;
  await app.click("button.tab", "設定");
  await app.until("label.check input:enabled");
  assert.deepEqual(await settings(), { keepPredictions: false, checkUpdates: true });
  await app.js(toggle);
  await sleep(300);
  assert.deepEqual(await settings(), { keepPredictions: true, checkUpdates: false });
  await app.js(toggle);
  await sleep(300);
  assert.deepEqual(await settings(), { keepPredictions: false, checkUpdates: true });
  await app.until("button", "ファイルに書き出す");
  await app.until("span", "アプリの版");
  await app.fill("section.narrow select:not([aria-label])", "10");
  await sleep(300);
  assert.equal((await app.js(`window.__TAURI_INTERNALS__.invoke("alerts")`)).minutes, 10);
});

test("ボタンを押していないので、1件も送っていない。画面のエラーもない", async () => {
  await app.click("button.tab", "データ収集");
  await app.until("main", "データ収集");
  const status = await app.js(`window.__TAURI_INTERNALS__.invoke("collector_status")`);
  assert.equal(status.sentToday, 0);
  assert.deepEqual(app.errors, []);
});

test("閉じたときの窓の大きさと位置、文字の大きさ、足りない日の開け閉めで、次も開く", async () => {
  const file = demo.db.replace(/\.db$/, ".window.json");
  await app.js(`window.__TAURI_INTERNALS__.invoke("set_text_size", { percent: 125 })`);
  await app.js(`window.__TAURI_INTERNALS__.invoke("set_gaps_open", { open: true })`);
  await app.quit();
  const saved = JSON.parse(fs.readFileSync(file, "utf8"));
  const wanted = { ...saved.main, x: saved.main.x + 30, y: saved.main.y + 20, width: saved.main.width - 60, height: saved.main.height - 40 };
  fs.writeFileSync(file, JSON.stringify({ ...saved, main: wanted }));
  app = await openApp(demo);
  const ask = (what: string) => app.js(`window.__TAURI_INTERNALS__.invoke("plugin:window|${what}", { label: "main" })`);
  const [position, size] = [await ask("outer_position"), await ask("inner_size")];
  assert.deepEqual([position.x, position.y, size.width, size.height], [wanted.x, wanted.y, wanted.width, wanted.height]);
  assert.equal(await ask("is_visible"), true);
  assert.equal(await app.js("innerWidth"), SIZE.width / 1.25);
  await app.click("button.tab", "開催・レース");
  await app.until(".gaps button[aria-expanded=true]", "足りない日");
});
