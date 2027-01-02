// 控えを別の PC に移せるかを、2台で確かめる。CI では、この2つを別々の PC で走らせる。
//   node tests/screens/move.ts make <フォルダ>     1台目。架空のデータで控えを作り、中身の控え書きを添える
//   node tests/screens/move.ts restore <フォルダ>  2台目。何も集めていないアプリに戻し、控え書きと比べる
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { makeDemo, openApp, openDay, removeDemo, yesterday, type App } from "./app.ts";

/** この PC と公式サイトの間のことなので、控えからは戻さない表 */
const LEFT_BEHIND = ["request_log", "collect_tasks", "user_alerts"];

/** この PC だけの番号から作った印。CI の PC は、どれも同じ名前なので、名前では見分けられない */
function machine(): string {
  const command = "(Get-CimInstance Win32_ComputerSystemProduct).UUID";
  const uuid = execFileSync("powershell", ["-NoProfile", "-Command", command], { encoding: "utf8" }).trim();
  assert.match(uuid, /^[0-9A-F-]{36}$/i);
  return createHash("sha256").update(uuid).digest("hex").slice(0, 8);
}

/** 表ごとの、行の数と中身の指紋 */
function tables(db: string): Record<string, string> {
  const conn = new DatabaseSync(db, { readOnly: true });
  try {
    const names = conn.prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").all();
    return Object.fromEntries(
      names
        .map((row) => String(row["name"]))
        .filter((name) => !LEFT_BEHIND.includes(name))
        .map((name) => {
          const rows = conn.prepare(`SELECT * FROM ${name}`).all();
          const lines = rows.map((row) => JSON.stringify(Object.values(row).map((v) => (v instanceof Uint8Array ? Buffer.from(v).toString("hex") : v))));
          return [name, `${rows.length} ${createHash("sha256").update(lines.sort().join("\n")).digest("hex")}`];
        }),
    );
  } finally {
    conn.close();
  }
}

/** 画面で見える、レースと選手の中身 */
async function screens(app: App, day: string) {
  await openDay(app, day);
  await app.click(".chips button", "12R");
  await app.until("figure.chart", "単勝オッズの推移");
  const race = { memo: await app.value("textarea"), results: await app.cells("table.results") };
  await app.click("table.results button");
  await app.until("figure.chart", "着順の推移");
  return { ...race, player: await app.text(".content h2"), history: await app.cells("table.history") };
}

const [mode, folder] = process.argv.slice(2);
assert.ok((mode === "make" || mode === "restore") && folder, "使い方: node tests/screens/move.ts make|restore <フォルダ>");
const [backup, notes] = [path.resolve(folder, "backup.db"), path.resolve(folder, "notes.json")];

if (mode === "make") {
  fs.mkdirSync(folder, { recursive: true });
  const demo = makeDemo();
  const app = await openApp(demo, { pick: backup });
  try {
    const day = yesterday(demo.db);
    const seen = await screens(app, day);
    assert.ok(seen.memo && seen.results.length === 8 && seen.history.length > 8, "比べる中身が足りない");
    await app.click("button.tab", "設定");
    await app.click("button", "控えを作る");
    await app.until("p[role=status]", "の控え(");
    fs.writeFileSync(notes, JSON.stringify({ maker: machine(), day, seen, tables: tables(demo.db) }));
  } finally {
    await app.close();
    removeDemo(demo.dir);
  }
  console.log(`PC ${machine()} で控えを作りました。${backup}`);
} else {
  const { maker, day, seen, tables: made } = JSON.parse(fs.readFileSync(notes, "utf8"));
  if (process.env["CI"]) assert.notEqual(machine(), maker, "同じ PC で戻している");
  // 1台目とは違う、空白と日本語の入った場所に戻す
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "別の PC "));
  const db = path.join(dir, "autorace.db");
  const app = await openApp({ dir, db }, { pick: backup });
  try {
    await app.click("button.tab", "設定");
    await app.click("button", "控えから戻す");
    await app.until("table.plan");
    const races = (await app.cells("table.plan"))[0];
    assert.equal(races?.[2], "0 レース", "まだ何も集めていないアプリに戻す");
    await app.click("button.primary", "入れ替える");
    await app.until(".banner", "控えの中身に入れ替えました。");
    assert.deepEqual(tables(db), made);
    assert.deepEqual(await screens(app, day), seen);
    assert.deepEqual(app.errors, []);
  } finally {
    await app.close();
    removeDemo(dir);
  }
  console.log(`PC ${maker} で作った控え(${races(made)} レース)を、PC ${machine()} で戻せました。`);
}

function races(made: Record<string, string>) {
  return made["races"]?.split(" ")[0];
}
