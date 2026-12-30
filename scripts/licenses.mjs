// アプリに組み込む部品の、著作権表示とライセンス文を1つにまとめる。配るときに付けるのが条件のため。
// ビルドにだけ使う道具は、配布物に入らないので載せない。

import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

const NAME = /^(licen[cs]es?|copying|copyright|notice|unlicense)([-_.].*)?$/i;
const NOT_TEXT = /\.(rs|js|json|toml|html)$/i;
const TARGET = "x86_64-pc-windows-msvc";

/** 部品のフォルダにあるライセンス文。`LICENSES/` のようなフォルダなら、その中も読む */
export function licenseTexts(dir) {
  return fs
    .readdirSync(dir, { withFileTypes: true })
    .filter((entry) => NAME.test(entry.name) && !NOT_TEXT.test(entry.name))
    .flatMap((entry) => {
      const full = path.join(dir, entry.name);
      if (!entry.isDirectory()) return [fs.readFileSync(full, "utf8")];
      const inside = fs.readdirSync(full, { withFileTypes: true }).filter((e) => e.isFile());
      return inside.map((e) => fs.readFileSync(path.join(full, e.name), "utf8"));
    });
}

function crates(root) {
  const cargo = (...args) =>
    execFileSync("cargo", args, { cwd: root, encoding: "utf8", maxBuffer: 1 << 28, stdio: ["ignore", "pipe", "inherit"] });
  const tree = ["tree", "--locked", "-p", "app", "--target", TARGET, "-e", "normal,no-proc-macro"];
  const used = new Set(
    cargo(...tree, "--prefix", "none", "-f", "{p}")
      .split(/\r?\n/)
      .map((line) => line.split(" ").slice(0, 2).join(" ")),
  );
  const { packages } = JSON.parse(cargo("metadata", "--locked", "--format-version", "1", "--filter-platform", TARGET));
  return packages
    .filter((p) => p.source && used.has(`${p.name} v${p.version}`))
    .map((p) => ({
      name: p.name,
      version: p.version,
      license: p.license ?? "",
      by: p.authors.map((a) => a.replace(/\s*<.*>/, "")).join(", "),
      url: p.repository ?? `https://crates.io/crates/${p.name}`,
      texts: licenseTexts(path.dirname(p.manifest_path)),
    }));
}

function npmPackages(root) {
  const lock = JSON.parse(fs.readFileSync(path.join(root, "package-lock.json"), "utf8"));
  return Object.entries(lock.packages)
    .filter(([place, p]) => place && !p.dev)
    .map(([place, p]) => {
      const name = place.replace(/^.*node_modules\//, "");
      const texts = licenseTexts(path.join(root, place));
      return { name, version: p.version, license: p.license, by: "", url: `https://www.npmjs.com/package/${name}`, texts };
    });
}

const RUST = {
  name: "Rust standard library",
  version: "",
  license: "MIT OR Apache-2.0",
  by: "The Rust Project Contributors",
  url: "https://github.com/rust-lang/rust",
  texts: [],
};

export const collect = (root) => [RUST, ...crates(root), ...npmPackages(root)];

/** 同じ文は1度だけ載せ、どの部品のものかを頭に付ける */
export function render(packages) {
  const label = (p) => `${p.name} ${p.version}`.trim();
  const sorted = packages.toSorted((a, b) => label(a).localeCompare(label(b), "en"));
  const byText = new Map();
  for (const p of sorted) {
    for (const raw of p.texts) {
      const text = raw.replace(/^\uFEFF/, "").replace(/\r\n?/g, "\n").trim();
      const key = text.replace(/\s+/g, " ");
      if (!key) continue;
      const same = byText.get(key) ?? { text, names: new Set() };
      same.names.add(label(p));
      byText.set(key, same);
    }
  }
  const line = "=".repeat(78);
  return [
    "このアプリに組み込んでいる部品と、そのライセンスです。",
    ...sorted.map((p) => [label(p), p.license, p.by, p.url].filter(Boolean).join(" | ")),
    ...[...byText.values()].map(({ text, names }) => `${line}\n${[...names].join(", ")}\n${line}\n\n${text}`),
  ]
    .join("\n\n")
    .concat("\n");
}
