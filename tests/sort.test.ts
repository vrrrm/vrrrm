import assert from "node:assert/strict";
import { test } from "node:test";
import { isReload } from "../src/reload.ts";
import { isDescending, nextSort, rankValue, type Sort, type SortColumn, sortRows } from "../src/sort.ts";

interface Row {
  name: string;
  time: number | null;
  wins: number | null;
}

const COLUMNS = new Map<string, SortColumn<Row>>([
  ["タイム", { value: (r) => r.time }],
  ["優勝", { value: (r) => r.wins, high: true }],
]);
const ROWS: Row[] = [
  { name: "a", time: 3.4, wins: 0 },
  { name: "b", time: null, wins: 12 },
  { name: "c", time: 3.3, wins: null },
  { name: "d", time: 3.4, wins: 3 },
];
const order = (sort: Sort | null) => sortRows(ROWS, sort, COLUMNS).map((r) => r.name).join("");

test("良い順と、その逆に並び、値のない行はどちらでも最後になる", () => {
  assert.equal(order({ key: "タイム", reversed: false }), "cadb", "同じ値は、元の順のまま");
  assert.equal(order({ key: "タイム", reversed: true }), "adcb");
  assert.equal(order({ key: "優勝", reversed: false }), "bdac", "0 は、値がないのとは違う");
  assert.equal(order({ key: "優勝", reversed: true }), "adbc");
  assert.equal(order(null), "abcd");
  assert.equal(order({ key: "この表にない列", reversed: false }), "abcd");
  assert.equal(ROWS.map((r) => r.name).join(""), "abcd", "元の並びは変えない");
});

test("見出しを押すたびに、良い順、その逆、元の順と替わる", () => {
  const first = nextSort(null, "優勝");
  const second = nextSort(first, "優勝");
  assert.deepEqual([first, second], [{ key: "優勝", reversed: false }, { key: "優勝", reversed: true }]);
  assert.equal(nextSort(second, "優勝"), null);
  assert.deepEqual(nextSort(second, "タイム"), { key: "タイム", reversed: false }, "ほかの列は、良い順から");
  assert.deepEqual([isDescending(first!, true), isDescending(second!, true)], [true, false]);
  assert.deepEqual([isDescending(first!), isDescending(second!)], [false, true]);
});

test("ランクは、S、A、B の順で、同じ級の中は番号の順", () => {
  const ranks = ["B-1", "A-200", "S-10", "A-9", "S-9"];
  assert.deepEqual(ranks.sort((a, b) => rankValue(a)! - rankValue(b)!), ["S-9", "S-10", "A-9", "A-200", "B-1"]);
  assert.deepEqual([rankValue(null), rankValue(""), rankValue("C-1"), rankValue("S")], [null, null, null, null]);
});

test("画面を読み直すキーだけを止める", () => {
  const key = (key: string, ctrlKey = false, altKey = false) => isReload({ key, ctrlKey, altKey });
  assert.ok(key("F5") && key("F5", true) && key("r", true) && key("R", true) && key("BrowserRefresh"));
  assert.ok(!key("r") && !key("R") && !key("f", true) && !key("p", true) && !key("F4") && !key("r", true, true));
});
