// src-tauri/icons の SVG から、アプリのアイコンを作り直す。
//
//   node scripts/icons.mjs
//
// 小さい表示では細かい波がつぶれるので、大きさごとに別の絵を使う。

import { execFileSync } from "node:child_process";
import { copyFileSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

process.chdir(join(import.meta.dirname, ".."));
const icons = "src-tauri/icons";
const cli = "node_modules/@tauri-apps/cli/tauri.js";
const work = mkdtempSync(join(tmpdir(), "vrrrm-icons-"));

/** 絵を描き、できたファイルのフォルダを返す。sizes が空なら一式(icns など)を作る。 */
function render(name, sizes) {
  const out = join(work, `${name}-${sizes.length}`);
  const png = sizes.flatMap((size) => ["-p", String(size)]);
  execFileSync(process.execPath, [cli, "icon", join(icons, `${name}.svg`), "-o", out, ...png], { stdio: "pipe" });
  return out;
}

/** PNG を並べて ICO にする。 */
function ico(layers) {
  const head = Buffer.alloc(6 + 16 * layers.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(layers.length, 4);
  let offset = head.length;
  layers.forEach(({ size, data }, i) => {
    const at = 6 + 16 * i;
    head[at] = head[at + 1] = size % 256; // 256 は 0 と書く決まり
    head.writeUInt16LE(1, at + 4);
    head.writeUInt16LE(32, at + 6);
    head.writeUInt32LE(data.length, at + 8);
    head.writeUInt32LE(offset, at + 12);
    offset += data.length;
  });
  return Buffer.concat([head, ...layers.map((layer) => layer.data)]);
}

try {
  const layers = [
    ["icon-small", [16, 20, 24]],
    ["icon-mid", [32, 40, 48]],
    ["icon", [64, 96, 128, 256]],
  ].flatMap(([name, sizes]) => {
    const out = render(name, sizes);
    return sizes.map((size) => ({ size, data: readFileSync(join(out, `${size}x${size}.png`)) }));
  });
  writeFileSync(join(icons, "icon.ico"), ico(layers));
  writeFileSync(join(icons, "32x32.png"), layers.find((layer) => layer.size === 32).data);

  const all = render("icon", []);
  for (const file of ["128x128.png", "128x128@2x.png", "icon.png", "icon.icns"]) {
    copyFileSync(join(all, file), join(icons, file));
  }
} finally {
  rmSync(work, { recursive: true });
}
