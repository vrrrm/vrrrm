import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { after, before, test } from "node:test";
import { makeDemo, openApp, openDay, removeDemo, yesterday, type App } from "./app.ts";

let demo: ReturnType<typeof makeDemo>;
let app: App;
let backup: string;

before(async () => {
  demo = makeDemo();
  backup = path.join(demo.dir, "控え.db");
  app = await openApp(demo, { pick: backup });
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
