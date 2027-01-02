// 開発版のアプリを架空のデータで開き、画面(WebView2)の開発者用の口から操作する。
// 送り先を PC の中の閉じた口にするので、公式サイトには何も届かない。
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { DatabaseSync } from "node:sqlite";
import { inflateSync } from "node:zlib";
import { monthLabel } from "../../src/format.ts";

export const ROOT = path.join(import.meta.dirname, "../..");
const EXE = path.join(ROOT, "target/debug/vrrrm.exe");
const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** 新しいフォルダに、架空の開催の入った DB を作る */
export function makeDemo(): { dir: string; db: string } {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "vrrrm-screens-"));
  const db = path.join(dir, "demo.db");
  const made = spawnSync("cargo", ["run", "-q", "-p", "store", "--example", "demo", "--", db], {
    cwd: ROOT,
    stdio: "inherit",
  });
  assert.equal(made.status, 0, "架空のデータを作れない");
  return { dir, db };
}

const read = new Map<string, [name: string, body: any][]>();

/** 保存した応答を、アプリを通さずに読む。`resource` は LIKE の形で、名前と中身の組を古い順に返す。送らないので、増えない */
export function readAll(db: string, resource: string): [name: string, body: any][] {
  const key = `${db} ${resource}`;
  const rows = read.get(key) ?? readRows(db, resource);
  read.set(key, rows);
  return rows;
}

function readRows(db: string, resource: string): [name: string, body: any][] {
  const conn = new DatabaseSync(db, { readOnly: true });
  try {
    return conn
      .prepare("SELECT resource, body_z FROM raw_responses WHERE resource LIKE ? ORDER BY raw_id")
      .all(resource)
      .map((row) => [String(row["resource"]), JSON.parse(inflateSync(row["body_z"] as Uint8Array).toString())]);
  } finally {
    conn.close();
  }
}

export function readRaw(db: string, resource: string): any {
  const last = readAll(db, resource).at(-1);
  assert.ok(last, `${resource} がない`);
  return last[1];
}

/** 架空の開催の、昨日の日付 */
export function yesterday(db: string): string {
  const [today] = readRaw(db, "hold/today").today;
  return new Date(Date.parse(today.periodStartDate) - 86_400_000).toISOString().slice(0, 10);
}

/** 保存した応答だけから数えた、選手ごとの着順。`{選手: {"日付/場/R": 着順}}`。完走した走だけ */
export function countRuns(db: string): Map<string, Map<string, number>> {
  const runs = new Map<string, Map<string, number>>();
  const add = (player: string, race: [date: string, place: number | string, no: number | string], order: number) => {
    if (order < 1 || order > 8) return;
    if (!runs.has(player)) runs.set(player, new Map());
    runs.get(player)!.set(`${race[0]}/${race[1]}/${String(race[2]).padStart(2, "0")}`, order);
  };
  for (const [, body] of readAll(db, "program/%")) {
    for (const list of Object.keys(body).filter((key) => /^latest\d+.*List$/.test(key))) {
      for (const [player, value] of Object.entries<any>(body[list])) {
        for (const r of Array.isArray(value) ? value : (value.raceList ?? [])) {
          add(player, [r.raceDate, r.placeCode, r.raceNo], Number(r.order));
        }
      }
    }
  }
  for (const [name, body] of readAll(db, "result/%")) {
    const [, place, date, no] = name.split("/") as [string, string, string, string];
    for (const r of body.raceResult) add(r.playerCode, [date, place, no], r.order);
  }
  return runs;
}

/** 対戦成績の表に出るはずの文字 */
export function expectedVersus(runs: ReturnType<typeof countRuns>, race: string, players: string[]): string[][] {
  const before = (player: string) => [...(runs.get(player) ?? [])].filter(([key]) => key < race);
  return players.map((player) =>
    players.map((other) => {
      if (player === other) return "";
      const theirs = new Map(before(other));
      const met = before(player).filter(([key]) => theirs.has(key));
      const count = (test: (gap: number) => boolean) => met.filter(([key, order]) => test(order - theirs.get(key)!)).length;
      const tied = count((gap) => gap === 0);
      return met.length === 0 ? "-" : `${count((gap) => gap < 0)}-${count((gap) => gap > 0)}${tied ? ` 同着${tied}` : ""}`;
    }),
  );
}

async function freePort(): Promise<number> {
  const server = net.createServer().listen(0, "127.0.0.1");
  await new Promise((done) => server.once("listening", done));
  const { port } = server.address() as net.AddressInfo;
  await new Promise((done) => server.close(done));
  return port;
}

/** 開いたときの、窓の中の大きさ */
export const SIZE = { width: 1100, height: 932 };

export type App = Awaited<ReturnType<typeof openApp>>;

interface Options {
  /** アプリに今だと思わせる日本時間(例 `2026-12-31T16:30:00`) */
  now?: string;
  /** ファイルを選ぶ画面の代わりに渡す場所 */
  pick?: string;
  /** 公式サイトの代わりに送る先。なければ、どこにも届かない */
  site?: string;
}

export async function openApp({ dir, db }: { dir: string; db: string }, { now, pick, site }: Options = {}) {
  assert.ok(fs.existsSync(EXE), "先に npm run tauri build -- --debug --no-bundle でアプリを作ってください");
  const [port, closed] = [await freePort(), await freePort()];
  const child = spawn(EXE, [], {
    stdio: "inherit",
    env: {
      ...process.env,
      AUTORACE_DB: db,
      AUTORACE_SITE: site ?? `http://127.0.0.1:${closed}`,
      WEBVIEW2_USER_DATA_FOLDER: path.join(dir, "webview"),
      AUTORACE_DEBUG_PORT: String(port),
      ...(now && { AUTORACE_NOW: now }),
      ...(pick && { AUTORACE_PICK: pick }),
    },
  });

  const exited = new Promise((done) => child.once("exit", done));

  let url: string | undefined;
  for (const end = Date.now() + 60_000; !url && Date.now() < end && child.exitCode === null; await sleep(200)) {
    const pages = await fetch(`http://127.0.0.1:${port}/json`).then((r) => r.json(), () => []);
    url = pages.find((p: any) => p.type === "page" && p.url.includes("tauri"))?.webSocketDebuggerUrl;
  }
  if (!url) {
    child.kill();
    throw new Error("アプリの画面が開かない");
  }

  const ws = new WebSocket(url);
  await new Promise((done, fail) => {
    ws.onopen = done;
    ws.onerror = fail;
  });
  const waits = new Map<number, { done: (value: any) => void; fail: (e: Error) => void }>();
  /** 画面で起きたエラー */
  const errors: string[] = [];
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(String(data));
    if (m.id) {
      const wait = waits.get(m.id);
      waits.delete(m.id);
      if (m.error) wait?.fail(new Error(m.error.message));
      else wait?.done(m.result);
    } else if (m.method === "Runtime.exceptionThrown") {
      errors.push(m.params.exceptionDetails.exception?.description ?? m.params.exceptionDetails.text);
    } else if (m.method === "Runtime.consoleAPICalled" && m.params.type === "error") {
      errors.push(m.params.args.map((a: any) => a.value ?? a.description).join(" "));
    }
  };
  let id = 0;
  const send = (method: string, params: object = {}) =>
    new Promise<any>((done, fail) => {
      waits.set(++id, { done, fail });
      ws.send(JSON.stringify({ id, method, params }));
    });
  await send("Runtime.enable");
  await send("Page.enable");
  // ほかの窓が前に出ると、グラフは読んでいた値を消す。テストの途中で PC を使っても、結果が変わらないようにする
  await send("Emulation.setFocusEmulationEnabled", { enabled: true });
  await send("Emulation.setDeviceMetricsOverride", { ...SIZE, deviceScaleFactor: 1.5, mobile: false });
  // PC の設定に左右されないように、明るい配色で開く
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: "light" }] });

  const js = async (expression: string): Promise<any> => {
    const r = await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true });
    if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
    return r.result.value;
  };
  /** 見えている要素だけ。タブは隠すだけなので、ほかの画面の中身も残っている */
  const all = (selector: string, text = "") =>
    `[...document.querySelectorAll(${JSON.stringify(selector)})]
       .filter((e) => e.checkVisibility() && e.textContent.includes(${JSON.stringify(text)}))`;

  const until = async (selector: string, text = "", limit = 15_000) => {
    for (const end = Date.now() + limit; !(await js(`${all(selector, text)}.length > 0`)); await sleep(50)) {
      if (Date.now() > end) throw new Error(`待っても出ない: ${selector} ${text}\n${await js("document.body.innerText")}`);
    }
  };
  const app = {
    errors,
    js,
    until,
    count: (selector: string, text = ""): Promise<number> => js(`${all(selector, text)}.length`),
    value: (selector: string): Promise<string> => js(`${all(selector)}[0].value`),
    text: (selector: string): Promise<string> => js(`${all(selector)}.map((e) => e.innerText).join("\\n")`),
    /** 表の中身。行ごと、列ごとの文字 */
    cells: (table: string): Promise<string[][]> =>
      js(`${all(`${table} tbody tr`)}.map((tr) => [...tr.cells].map((c) => c.innerText.trim()))`),
    click: async (selector: string, text = "") => {
      await until(selector, text);
      await js(`${all(selector, text)}[0].click()`);
      await sleep(150);
    },
    /** 人が打ったのと同じ形で、入力欄の中身を替える */
    fill: async (selector: string, value: string) => {
      await until(selector);
      await js(`{
        const e = ${all(selector)}[0];
        Object.getOwnPropertyDescriptor(Object.getPrototypeOf(e), "value").set.call(e, ${JSON.stringify(value)});
        e.dispatchEvent(new Event("input", { bubbles: true }));
        e.dispatchEvent(new Event("change", { bubbles: true }));
      }`);
    },
    /** 人が押したのと同じ形で、キーを1つ押す。`keyCode` は Windows のキーの番号 */
    press: async (key: string, { alt = false, ctrl = false, keyCode = 0 } = {}) => {
      const event = { key, code: key, modifiers: (alt ? 1 : 0) + (ctrl ? 2 : 0), windowsVirtualKeyCode: keyCode };
      for (const type of ["keyDown", "keyUp"]) await send("Input.dispatchKeyEvent", { type, ...event });
      await sleep(150);
    },
    /** マウスの横にあるボタンを押す */
    side: async (button: "back" | "forward") => {
      for (const type of ["mousePressed", "mouseReleased"]) {
        await send("Input.dispatchMouseEvent", { type, x: 600, y: 500, button, clickCount: 1 });
      }
      await sleep(150);
    },
    /** 窓の中の大きさを変える */
    resize: async (width: number, height: number) => {
      await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1.5, mobile: false });
      await sleep(150);
    },
    /** 見えている範囲か、`selector` の要素だけを撮る */
    photo: async (file: string, height: number, selector?: string) => {
      await send("Emulation.setDeviceMetricsOverride", { width: 1100, height, deviceScaleFactor: 1.5, mobile: false });
      if (selector) await js(`${all(selector)}[0].scrollIntoView({ block: "center" })`);
      // 本物のマウスが窓の上にあると、その場所が押す前の色になる
      await send("Input.dispatchMouseEvent", { type: "mouseMoved", x: 1, y: 1 });
      await sleep(400);
      const clip = selector
        ? await js(`(({ x, y, width, height }) => ({ x: x - 14, y: y - 8, width: width + 28, height: height + 16, scale: 1 }))(
            ${all(selector)}[0].getBoundingClientRect())`)
        : undefined;
      const { data } = await send("Page.captureScreenshot", { format: "png", ...(clip && { clip }) });
      fs.writeFileSync(file, Buffer.from(data, "base64"));
    },
    /** 人が × を押したのと同じ合図で閉じる */
    quit: async () => {
      ws.close();
      const asked = spawnSync("taskkill", ["/PID", String(child.pid)]);
      assert.equal(asked.status, 0, "閉じる合図を送れない");
      for (const end = Date.now() + 15_000; child.exitCode === null; await sleep(50)) {
        if (Date.now() > end) throw new Error("合図を送っても、アプリが閉じない");
      }
    },
    close: async () => {
      ws.close();
      child.kill();
      await exited;
    },
  };
  await until("nav button");
  return app;
}

/** `day` の月を開いて、開催を選ぶ。今日が月の1日だと、昨日の月は畳まれている */
export async function openDay(app: App, day: string, label = "3日目"): Promise<void> {
  const month = JSON.stringify(monthLabel(day.slice(0, 7)));
  await app.click("button.tab", "開催・レース");
  await app.until("aside button.month");
  await app.js(`[...document.querySelectorAll("aside button.month[aria-expanded=false]")]
    .find((b) => b.textContent.startsWith(${month}))?.click()`);
  await app.click("aside button.item", label);
}

/** 閉じた直後は WebView2 がまだファイルをつかんでいるので、少し待って消す */
export function removeDemo(dir: string): void {
  fs.rmSync(dir, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
}
