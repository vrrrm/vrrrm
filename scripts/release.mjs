// 配布するインストーラと latest.json を release/ に作る。どこにも送らない。
//
//   npm run release
//
// 署名の秘密鍵は、環境変数 TAURI_SIGNING_PRIVATE_KEY か ~/.tauri/autorace-next.key から読む。

import { spawnSync } from "node:child_process";
import { createHash, createPublicKey, verify } from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { collect, render } from "./licenses.mjs";

const ROOT = path.resolve(import.meta.dirname, "..");
const KEY_FILE = path.join(os.homedir(), ".tauri", "autorace-next.key");
const LATEST = /^https:\/\/github\.com\/([\w.-]+\/[\w.-]+)\/releases\/latest\/download\/latest\.json$/;

/** `latest.json` の場所から、配信元のリポジトリを読む */
export const repositoryOf = (config) => config.plugins.updater.endpoints[0]?.match(LATEST)?.[1];

/** 配る前に直すこと。空なら配れる */
export function problems({ config, packageVersion, cargoVersion, tag, repository, hasKey }) {
  const { updater } = config.plugins;
  const source = repositoryOf(config);
  const found = [];
  if (config.identifier.startsWith("dev.local.") || config.app.windows.some((w) => w.title.includes("仮"))) {
    found.push("アプリの名前と ID が仮のままです。配った後に変えると、別のアプリになります");
  }
  if (!source || updater.endpoints.length !== 1) {
    found.push("更新の配信元が決まっていません(plugins.updater.endpoints)");
  } else if (repository && repository !== source) {
    found.push(`更新の配信元は ${source} ですが、いまのリポジトリは ${repository} です`);
  }
  if (updater.dangerousInsecureTransportProtocol || updater.allowDowngrades || !updater.requireSignedVersion) {
    found.push("更新の安全のための設定が外れています(plugins.updater)");
  }
  if (packageVersion !== cargoVersion) {
    found.push(`版が違います: package.json は ${packageVersion}、Cargo.toml は ${cargoVersion}`);
  }
  if (tag && tag !== `v${cargoVersion}`) found.push(`タグは ${tag} ですが、版は ${cargoVersion} です`);
  if (!hasKey) found.push(`署名の秘密鍵がありません(${KEY_FILE})`);
  return found;
}

const decode = (text) => Buffer.from(text, "base64");

/** アプリに入れた公開鍵で確かめられる署名か。違う鍵で配ると、誰も更新できなくなる */
export function isSignedFor(installer, signature, pubkey, version) {
  // 「untrusted comment: …」の次の行が本体。先頭の2バイトが方式、次の8バイトが鍵の番号
  const [, body, comment] = decode(signature).toString().split(/\r?\n/);
  const [signed, key] = [decode(body), decode(decode(pubkey).toString().split(/\r?\n/)[1])];
  if (signed.subarray(0, 2).toString() !== "ED" || !signed.subarray(2, 10).equals(key.subarray(2, 10))) return false;
  if (!comment.split("\t").includes(`version:${version}`)) return false;
  const jwk = { kty: "OKP", crv: "Ed25519", x: key.subarray(10).toString("base64url") };
  const digest = createHash("blake2b512").update(installer).digest();
  return verify(null, digest, createPublicKey({ key: jwk, format: "jwk" }), signed.subarray(10));
}

export const latestJson = ({ version, url, signature, date }) => ({
  version,
  pub_date: date.toISOString(),
  platforms: { "windows-x86_64": { signature, url } },
});

function stop(reason) {
  console.error(reason);
  process.exit(1);
}

function main() {
  const read = (file) => fs.readFileSync(path.join(ROOT, file), "utf8");
  const config = JSON.parse(read("src-tauri/tauri.conf.json"));
  const { name, version: packageVersion } = JSON.parse(read("package.json"));
  const version = read("Cargo.toml").match(/^\[workspace\.package\]\r?\nversion = "(.+)"/m)?.[1];
  const { GITHUB_REF_TYPE, GITHUB_REF_NAME, GITHUB_REPOSITORY, TAURI_SIGNING_PRIVATE_KEY } = process.env;
  const found = problems({
    config,
    packageVersion,
    cargoVersion: version,
    tag: GITHUB_REF_TYPE === "tag" ? GITHUB_REF_NAME : undefined,
    repository: GITHUB_REPOSITORY,
    hasKey: Boolean(TAURI_SIGNING_PRIVATE_KEY) || fs.existsSync(KEY_FILE),
  });
  if (found.length > 0) {
    stop(["配布用のビルドを始めません。", ...found.map((f) => `- ${f}`)].join("\n"));
  }

  const target = process.env.CARGO_TARGET_DIR ?? path.join(ROOT, "target");
  const built = path.join(target, "release/bundle/nsis", `${config.productName}_${version}_x64-setup.exe`);
  // 前に作ったものを、今回のものと取り違えない
  for (const file of [built, `${built}.sig`]) fs.rmSync(file, { force: true });
  const licenses = path.join(target, "THIRD-PARTY-LICENSES.txt");
  fs.mkdirSync(target, { recursive: true });
  fs.writeFileSync(licenses, render(collect(ROOT)));
  const resources = { [licenses.replaceAll("\\", "/")]: path.basename(licenses) };
  const overlay = JSON.stringify({ bundle: { createUpdaterArtifacts: true, resources } });
  const tauri = path.join(ROOT, "node_modules/@tauri-apps/cli/tauri.js");
  const { status } = spawnSync(process.execPath, [tauri, "build", "--ci", "--config", overlay], {
    cwd: ROOT,
    stdio: "inherit",
    env: { ...process.env, TAURI_SIGNING_PRIVATE_KEY: TAURI_SIGNING_PRIVATE_KEY || KEY_FILE },
  });
  if (status !== 0) stop("ビルドに失敗しました。理由は上に出ています");

  const installer = fs.readFileSync(built);
  const signature = fs.readFileSync(`${built}.sig`, "utf8").trim();
  if (!isSignedFor(installer, signature, config.plugins.updater.pubkey, version)) {
    stop("署名が、アプリに入れた公開鍵と合いません。秘密鍵を確かめてください");
  }
  // GitHub は空白や日本語のファイル名を変えるので、英数字の名前で配る
  const file = `${name}_${version}_x64-setup.exe`;
  const url = `https://github.com/${repositoryOf(config)}/releases/download/v${version}/${file}`;
  const out = path.join(ROOT, "release");
  fs.rmSync(out, { recursive: true, force: true });
  fs.mkdirSync(out);
  fs.writeFileSync(path.join(out, file), installer);
  const latest = latestJson({ version, url, signature, date: new Date() });
  fs.writeFileSync(path.join(out, "latest.json"), `${JSON.stringify(latest, null, 2)}\n`);
  console.log(`release/ に ${file} と latest.json を作りました`);
}

if (process.argv[1] === fileURLToPath(import.meta.url)) main();
