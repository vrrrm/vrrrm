import assert from "node:assert/strict";
import { test } from "node:test";
import { lapLabel } from "../src/format.ts";
import { linePath, pickLabels, spread } from "../src/plot.ts";

test("値のない所では線を切る", () => {
  assert.equal(linePath([[0, 1], [2, 3], null, [4, 5], [6, 7]]), "M0,1L2,3M4,5L6,7");
  assert.equal(linePath([null, [1, 1]]), "M1,1");
  assert.equal(linePath([]), "");
});

test("重なる位置は離し、下にはみ出さない", () => {
  assert.deepEqual(spread([10, 50], 20, 100), [10, 50]);
  assert.deepEqual(spread([10, 12, 13], 20, 100), [10, 30, 50]);
  assert.deepEqual(spread([80, 95, 99], 20, 100), [60, 80, 100]);
  assert.deepEqual(spread([], 20, 100), []);
});

test("目盛りの文字は重ならない所だけに出す", () => {
  assert.deepEqual(pickLabels([0, 100, 200], 80), [0, 1, 2]);
  assert.deepEqual(pickLabels([0, 10, 90, 150, 200], 80), [0, 2, 4]);
  assert.deepEqual(pickLabels([0, 10], 80), [1]);
  assert.deepEqual(pickLabels([5], 80), [0]);
  assert.deepEqual(pickLabels([], 80), []);
});

test("最後の周はゴール", () => {
  assert.equal(lapLabel(0, 7), "1周目");
  assert.equal(lapLabel(5, 7), "6周目");
  assert.equal(lapLabel(6, 7), "ゴール");
});
