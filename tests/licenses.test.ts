import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { licenseTexts, render } from "../scripts/licenses.mjs";

const part = (name: string, ...texts: string[]) => ({
  name,
  version: "1.0.0",
  license: "MIT",
  by: `${name} の作者`,
  url: `https://example.com/${name}`,
  texts,
});

test("同じライセンス文は1度だけ載せ、違う著作権表示は残す", () => {
  const got = render([part("b", "共通の文\r\n2行目"), part("a", "共通の文\n2行目\n"), part("c", "別の文")]);
  assert.equal(got.split("共通の文").length - 1, 1);
  assert.match(got, /\na 1\.0\.0, b 1\.0\.0\n=+\n\n共通の文\n2行目\n/);
  assert.match(got, /\nc 1\.0\.0\n=+\n\n別の文\n/);
});

test("ライセンス文のない部品も、作者と入手先を載せる", () => {
  assert.match(render([part("a")]), /^a 1\.0\.0 \| MIT \| a の作者 \| https:\/\/example\.com\/a$/m);
});

test("部品のフォルダから、ライセンス文だけを読む", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "licenses-"));
  try {
    fs.mkdirSync(path.join(dir, "LICENSES"));
    const files = ["LICENSE-MIT", "NOTICE.txt", "UNLICENSE", "LICENSES/BSD.txt", "README.md", "license.rs", "licensed.txt"];
    for (const file of files) fs.writeFileSync(path.join(dir, file), file);
    assert.deepEqual(licenseTexts(dir).sort(), ["LICENSE-MIT", "LICENSES/BSD.txt", "NOTICE.txt", "UNLICENSE"].sort());
  } finally {
    fs.rmSync(dir, { recursive: true });
  }
});
