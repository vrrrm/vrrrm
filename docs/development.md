# 開発

使い方は [README](../README.md)、設計の理由と進め方は [design.md](design.md) にあります。

## 構成

| 場所 | 役割 |
|---|---|
| `crates/parse` | 応答の JSON を型に変える。通信も DB も使わない |
| `crates/store` | 原本と表を SQLite に保存し、画面に出す形で読み出す。表の定義は [0001_init.sql](../crates/store/migrations/0001_init.sql) |
| `crates/collector` | サイトへの送信。間隔・上限・停止・再開をここだけで決める |
| `src-tauri` | 画面と上の3つをつなぐ |
| `src` | React の画面。`src/generated` の型は `cargo test` が書き出すので、手で直さない |

## 動かす

Rust(stable)、Node.js 22.18 以上、Windows では Microsoft C++ Build Tools が必要です。

```powershell
npm install
npm run tauri dev
```

普段のデータと分けて試すときは、環境変数 `AUTORACE_DB` に DB ファイルの場所を指定します。開発版では、`AUTORACE_SITE` に `http://127.0.0.1:ポート` を指定すると、公式サイトの代わりに自分の PC の中の偽サーバーへ送ります。`AUTORACE_NOW` に `2026-12-31T16:30:00` のような日本時間を指定すると、開いたときをその時刻とみなすので、締切の前後の画面をいつでも試せます(収集の間隔や1日の上限は、本当の時刻で数えます)。`AUTORACE_PICK` にファイルの場所を指定すると、控えを作るときと戻すときに、ファイルを選ぶ窓を出さずにその場所を使います。

## 確かめる

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
npm test
npm run build
```

画面は、開発版のアプリを架空のデータで開いて確かめます。窓がいくつか開いて、1分ほどで閉じます。締切前の知らせも確かめるので、Windows の通知が3つ出ます。ふだんのデータには触れず、公式サイトにも送りません。ボタンを押して送るところは、PC の中に立てた偽のサイトが相手です。

```powershell
npm run tauri build -- --debug --no-bundle
npm run test:screens
```

控えを別の PC に移せるかは、CI が2台の Windows で確かめます。手元でも、同じ PC の中でなら試せます。

```powershell
node tests/screens/move.ts make target/move
```

```powershell
node tests/screens/move.ts restore target/move
```

## 架空のデータ

次で、架空の開催の入った DB を作れます。昨日までの伊勢崎と、今日の川口が入ります。`AUTORACE_DB` にこのファイルを指定してアプリを開くと、集めなくても画面を試せます。

```powershell
cargo run -p store --example demo -- demo.db
```

README の写真も、このデータから撮り直せます。

```powershell
npm run photos
```

## 実際のデータの扱い

集めたデータは配りません。公式サイトの応答も、リポジトリに入れません。テストは架空の選手名で作ったデータ(`crates/parse/src/fixtures.rs`)を使い、README の写真も架空のデータで撮ります。

手元の応答で確かめたいときは `local-samples/responses.json` に `{"result/3/2026-12-26/1": {…}}` の形で置き、次を実行します。このフォルダは Git の対象外です。

```powershell
cargo test -p store -- --ignored --nocapture
```

まだ見たことのないコードや形の応答が手元の DB にないかは、次で探せます。ふだんのアプリの DB を書き込めない形で開き、公式サイトには何も送りません。

```powershell
cargo test -p store --test unseen -- --ignored --nocapture
```

見つかったら失敗し、一覧が出ます。意味を確かめたら、環境変数 `UPDATE_KNOWN` を `1` にして実行すると、`crates/store/tests/known_shapes.txt` に足されます。このファイルに入るのは項目の名前と型と、コードのような決まった値だけです。

## アイコン

元の絵は `src-tauri/icons` の SVG です。直したら、次で全サイズを作り直します。

```powershell
node scripts/icons.mjs
```
