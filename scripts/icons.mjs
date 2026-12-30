// src-tauri/icons の SVG から、アプリのアイコンと、インストーラの左に出る絵を作り直す。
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

const rgb = (hex) => [1, 3, 5].map((i) => Number.parseInt(hex.slice(i, i + 2), 16));

/** 点から線分までの距離 */
function distance(x, y, [ax, ay], [bx, by]) {
  const [dx, dy] = [bx - ax, by - ay];
  const t = Math.min(1, Math.max(0, ((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)));
  return Math.hypot(x - ax - t * dx, y - ay - t * dy);
}

/**
 * インストーラの最初と最後のページの左に出る縦長の絵。icon.svg の線を、下地の色の上に描く。
 * NSIS は BMP しか読めず、`tauri icon` は正方形しか作れないので、ここで描く。
 * 標準は 164x314 だが、画面の拡大で縁が荒れるので2倍で作る。
 */
function sidebar(svg) {
  const [width, height] = [328, 628];
  const [scale, left, top] = [1.16, 18, 156];
  const ground = rgb(/<rect[^>]* fill="(#\w{6})"/.exec(svg)[1]);
  const strokes = [...svg.matchAll(/<path d="(.+?)" stroke="(#\w{6})" stroke-width="(.+?)"/g)].map(([, d, color, w]) => ({
    points: [...d.matchAll(/([\d.]+) ([\d.]+)/g)].map(([, x, y]) => [x * scale + left, y * scale + top]),
    color: rgb(color),
    radius: (w * scale) / 2,
  }));

  const head = 54;
  const row = width * 3; // 4 の倍数なので、詰め物はいらない
  const bmp = Buffer.alloc(head + row * height);
  bmp.write("BM");
  bmp.writeUInt32LE(bmp.length, 2);
  bmp.writeUInt32LE(head, 10);
  bmp.writeUInt32LE(40, 14);
  bmp.writeInt32LE(width, 18);
  bmp.writeInt32LE(height, 22);
  bmp.writeUInt16LE(1, 26);
  bmp.writeUInt16LE(24, 28);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      let color = ground;
      for (const { points, color: ink, radius } of strokes) {
        const near = Math.min(...points.slice(1).map((to, i) => distance(x + 0.5, y + 0.5, points[i], to)));
        const cover = Math.min(1, Math.max(0, radius - near + 0.5));
        color = color.map((c, i) => c + (ink[i] - c) * cover);
      }
      // 下の行から、青・緑・赤の順に並べる
      bmp.set(color.map(Math.round).reverse(), head + row * (height - 1 - y) + x * 3);
    }
  }
  return bmp;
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

  writeFileSync(join(icons, "installer-side.bmp"), sidebar(readFileSync(join(icons, "icon.svg"), "utf8")));
} finally {
  rmSync(work, { recursive: true });
}
