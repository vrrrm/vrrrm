import assert from "node:assert/strict";
import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { test } from "node:test";
import { isSignedFor, latestJson, problems, repositoryOf } from "../scripts/release.mjs";

const updater = {
  pubkey: "",
  endpoints: ["https://github.com/example-org/example.app/releases/latest/download/latest.json"],
  requireSignedVersion: true,
};
const ready = {
  config: { identifier: "example.app", app: { windows: [{ title: "例" }] }, plugins: { updater } },
  packageVersion: "1.2.3",
  cargoVersion: "1.2.3",
  tag: "v1.2.3",
  repository: "example-org/example.app",
  hasKey: true,
};
const withUpdater = (change: object) => ({
  ...ready,
  config: { ...ready.config, plugins: { updater: { ...updater, ...change } } },
});

test("そろっていれば配れる", () => {
  assert.deepEqual(problems(ready), []);
  assert.deepEqual(problems({ ...ready, tag: undefined, repository: undefined }), []);
  assert.equal(repositoryOf(ready.config), "example-org/example.app");
});

test("そろっていなければ、配布用のビルドを始めない", () => {
  const cases = {
    "仮の ID": { ...ready, config: { ...ready.config, identifier: "dev.local.example" } },
    "仮の名前": { ...ready, config: { ...ready.config, app: { windows: [{ title: "例(仮)" }] } } },
    "配信元なし": withUpdater({ endpoints: [] }),
    "http の配信元": withUpdater({ endpoints: ["http://127.0.0.1:9/latest.json"] }),
    "別の配信元も見る": withUpdater({ endpoints: [updater.endpoints[0], "https://example.com/latest.json"] }),
    "別のリポジトリ": { ...ready, repository: "someone/example.app" },
    "暗号化しない通信": withUpdater({ dangerousInsecureTransportProtocol: true }),
    "古い版に戻せる": withUpdater({ allowDowngrades: true }),
    "版の署名を見ない": withUpdater({ requireSignedVersion: false }),
    "版の不一致": { ...ready, packageVersion: "1.2.4" },
    "タグの不一致": { ...ready, tag: "v1.2.4" },
    "鍵なし": { ...ready, hasKey: false },
  };
  for (const [name, input] of Object.entries(cases)) assert.equal(problems(input).length, 1, name);
});

test("アプリに入れた公開鍵に合う署名だけを通す", () => {
  const encode = (...lines: string[]) => Buffer.from(lines.join("\n")).toString("base64");
  const keyId = Buffer.from("12345678");
  const make = () => {
    const { publicKey, privateKey } = generateKeyPairSync("ed25519");
    const raw = Buffer.from(publicKey.export({ format: "jwk" }).x as string, "base64url");
    const body = Buffer.concat([Buffer.from("Ed"), keyId, raw]).toString("base64");
    return { privateKey, pubkey: encode("untrusted comment: 公開鍵", body, "") };
  };
  const installer = Buffer.from("インストーラ");
  const [ours, other] = [make(), make()];
  const signature = (key: typeof ours) => {
    const hash = createHash("blake2b512").update(installer).digest();
    const body = Buffer.concat([Buffer.from("ED"), keyId, sign(null, hash, key.privateKey)]).toString("base64");
    return encode("untrusted comment: 署名", body, "trusted comment: timestamp:1\tfile:a.exe\tversion:1.2.3", "", "");
  };
  assert.equal(isSignedFor(installer, signature(ours), ours.pubkey, "1.2.3"), true);
  assert.equal(isSignedFor(installer, signature(other), ours.pubkey, "1.2.3"), false, "違う鍵");
  assert.equal(isSignedFor(Buffer.from("別物"), signature(ours), ours.pubkey, "1.2.3"), false, "違う中身");
  assert.equal(isSignedFor(installer, signature(ours), ours.pubkey, "1.2.4"), false, "違う版");
});

test("latest.json は、更新の仕組みが読む形になる", () => {
  const url = "https://github.com/example-org/example.app/releases/download/v1.2.3/a.exe";
  const got = latestJson({ version: "1.2.3", url, signature: "署名", date: new Date(0) });
  assert.deepEqual(got, {
    version: "1.2.3",
    pub_date: "1970-01-01T00:00:00.000Z",
    platforms: { "windows-x86_64": { signature: "署名", url } },
  });
});
