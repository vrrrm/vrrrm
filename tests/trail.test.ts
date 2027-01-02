import assert from "node:assert/strict";
import { test } from "node:test";
import { go, START, step, type Trail, type View, viewOf } from "../src/trail.ts";

const race = (raceNo?: number, date = "2026-12-31") => ({ place: 3, date, ...(raceNo && { raceNo }) });
const visit = (...changes: Partial<View>[]): Trail => changes.reduce(go, START);

test("戻ると、タブも、選んでいたレースと選手も、そのときのものになる", () => {
  let trail = visit(
    { tab: "races", race: race(3) },
    { tab: "players", player: { code: "A" } },
    { player: { code: "B" } },
    { player: { code: "B", rival: "A" } },
  );
  const back: View[] = [];
  for (; trail.at > 0; ) back.push(viewOf((trail = step(trail, -1))));
  assert.deepEqual(back, [
    { tab: "players", race: race(3), player: { code: "B" } },
    { tab: "players", race: race(3), player: { code: "A" } },
    { tab: "races", race: race(3), player: null },
    { tab: "today", race: null, player: null },
  ]);
  assert.equal(step(trail, -1), trail, "いちばん前より前には戻らない");
  for (let i = 0; i < 9; i++) trail = step(trail, 1);
  assert.deepEqual(viewOf(trail).player, { code: "B", rival: "A" });
});

test("同じ日のレースを何レース移っても、1度で前の画面に戻る", () => {
  const list = visit({ tab: "races", race: race() });
  const turned = [1, 2, 3].reduce((trail, no) => go(trail, { race: race(no) }), list);
  assert.deepEqual(viewOf(turned).race, race(3));
  assert.deepEqual(viewOf(step(turned, -1)).race, race(), "一覧には戻れる");
  // ほかの日、節のまとめ、選手をはさんだときは、まとめない
  assert.deepEqual(viewOf(step(go(turned, { race: race(4, "2026-12-30") }), -1)).race, race(3));
  assert.deepEqual(viewOf(step(go(turned, { race: { ...race(), meeting: true } }), -1)).race, race(3));
  const player = go(turned, { tab: "players", player: { code: "A" } });
  assert.equal(viewOf(step(go(player, { tab: "races", race: race(4) }), -1)).tab, "players");
});

test("戻ってからほかへ移ると、進む先は消える。同じ画面を選び直しても、何も変わらない", () => {
  const trail = step(visit({ tab: "search" }, { tab: "collect" }, { tab: "settings" }), -1);
  assert.equal(go(trail, { tab: "collect" }), trail);
  const moved = go(trail, { tab: "players" });
  assert.deepEqual(moved.views.map((v) => v.tab), ["today", "search", "collect", "players"]);
  assert.equal(step(moved, 1), moved);
});
