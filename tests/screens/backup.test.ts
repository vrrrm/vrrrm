import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { after, before, test } from "node:test";
import { dayLabel } from "../../src/format.ts";
import { makeDemo, openApp, openDay, removeDemo, yesterday, type App } from "./app.ts";

let demo: ReturnType<typeof makeDemo>;
let app: App;
let backup: string;

before(async () => {
  demo = makeDemo();
  backup = path.join(demo.dir, "控え.db");
  // 架空のデータは、今日の3日前に控えを作ったことになっている
  const now = new Date(`${yesterday(demo.db)}T12:00:00Z`);
  now.setUTCDate(now.getUTCDate() + 40);
  app = await openApp(demo, { now: now.toISOString().slice(0, 19), pick: backup });
});

after(async () => {
  await app?.close();
  if (demo) removeDemo(demo.dir);
});

const invoke = (command: string, args: object = {}) =>
  app.js(`window.__TAURI_INTERNALS__.invoke(${JSON.stringify(command)}, ${JSON.stringify(args)})`);
const openMemo = async () => {
  await openDay(app, yesterday(demo.db));
  await app.click(".chips button", "12R");
  await app.until("textarea");
};
const settings = () => app.click("button.tab", "設定");

test("しばらく控えを作っていなければ知らせ、作ると消える", async () => {
  const made = new Date(`${yesterday(demo.db)}T12:00:00Z`);
  made.setUTCDate(made.getUTCDate() - 2);
  const day = dayLabel(made.toISOString().slice(0, 10), true);
  await app.until(".banner", `データの控えを、${day} から作っていません。`);
  await settings();
  await app.until(".narrow p", `最後に作ったのは ${day} です。`);
  await app.click(".banner button", "控えを作る");
  await app.until(".banner", `を作りました。${backup}`);
  const state = await invoke("backup_state");
  assert.equal(state.due, false);
  await app.until(".narrow p", `最後に作ったのは ${dayLabel(state.madeAt.slice(0, 10), true)} です。`);
  await app.click(".banner button", "閉じる");
  assert.equal(await app.count(".banner"), 0);
  fs.rmSync(backup);
});

test("控えを作り、後から変えたデータを、控えの時点に戻せる", async () => {
  await openMemo();
  const memo = await app.value("textarea");
  assert.ok(memo);

  await settings();
  await app.click("button", "控えを作る");
  await app.until("p[role=status]", `人の控え(`);
  const made = await app.text("p[role=status]");
  assert.ok(made.endsWith(backup), made);
  const bytes = fs.readFileSync(backup);
  assert.ok(made.includes(`${(bytes.length / 1e6).toFixed(1)} MB`), made);

  // 控えの後に、メモを書き換えて、お気に入りを足した
  await invoke("set_memo", { place: 3, date: yesterday(demo.db), raceNo: 12, memo: "控えの後に書いた" });
  await invoke("set_favorite", { code: "0096", on: true });
  await app.click("button", "控えから戻す");
  await app.until("table.plan");
  const plan = await app.cells("table.plan");
  assert.equal(plan.length, 5);
  for (const [label, kept, mine] of plan) {
    const count = (text: string | undefined) => Number(text!.replace(/\D/g, ""));
    if (label === "お気に入り") assert.equal(count(mine), count(kept) + 1);
    else assert.equal(mine, kept, label);
  }

  // やめれば、何も変わらない
  await app.click("button", "やめる");
  await app.until("button:not(:disabled)", "控えから戻す");
  assert.equal(await app.count("table.plan"), 0);
  await openMemo();
  assert.equal(await app.value("textarea"), "控えの後に書いた");

  await settings();
  await app.click("button", "控えから戻す");
  await app.click("button.primary", "入れ替える");
  await app.until(".banner", "控えの中身に入れ替えました。");
  await openMemo();
  assert.equal(await app.value("textarea"), memo);
  assert.deepEqual(fs.readFileSync(backup), bytes);

  // 前のデータは、同じフォルダに残る。用意した写しは残らない
  const databases = fs.readdirSync(demo.dir).filter((name) => /\.(db|restore)$/.test(name));
  const kept = databases.find((name) => name.includes("戻す前"));
  assert.ok(kept && databases.length === 3, databases.join());
  assert.ok((await app.text(".banner")).includes(path.join(demo.dir, kept)));
  await app.click(".banner button", "閉じる");
  assert.equal(await app.count(".banner"), 0);
});

test("控えでないファイルは、わけを出して、何も変えない", async () => {
  const size = fs.statSync(backup).size;
  fs.writeFileSync(backup, "控えではない");
  await settings();
  await app.click("button", "控えから戻す");
  await app.until("[role=alert]", "vrrrm のデータではありません");
  assert.equal(await app.count("table.plan"), 0);
  // 同じ名前で作り直せば、置き換わる
  await app.click("button", "控えを作る");
  await app.until("p[role=status]", "の控え(");
  assert.equal(fs.statSync(backup).size, size);
  assert.equal((await invoke("collector_status")).sentToday, 0);
  assert.deepEqual(app.errors, []);
});

test("「あとで」を押すと、開き直しても、しばらく知らせない", async () => {
  await app.close();
  const now = new Date(`${yesterday(demo.db)}T12:00:00Z`);
  const open = async (days: number) => {
    const at = new Date(now);
    at.setUTCDate(at.getUTCDate() + days);
    app = await openApp(demo, { now: at.toISOString().slice(0, 19) });
  };
  await open(80);
  await app.click(".banner button", "あとで");
  for (let i = 0; i < 100 && (await app.count(".banner")); i++) await new Promise((done) => setTimeout(done, 50));
  assert.equal(await app.count(".banner"), 0);
  await app.close();
  await open(86);
  await app.until("button.tab", "設定");
  assert.equal((await invoke("backup_state")).due, false);
  await app.close();
  await open(88);
  await app.until(".banner", "から作っていません。");
});
