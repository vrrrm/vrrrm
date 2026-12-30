# vrrrm

オートレースのデータを自分の PC に集めて見る、趣味のデスクトップアプリです。開発中です。収集と、開催・レース・選手・検索の画面、周回の順位とオッズの推移のグラフ、アプリの更新が動きます。

## 構成

| 場所 | 役割 |
|---|---|
| `crates/parse` | 応答の JSON を型に変える。通信も DB も使わない |
| `crates/store` | 原本と表を SQLite に保存し、画面に出す形で読み出す。表の定義は [0001_init.sql](crates/store/migrations/0001_init.sql) |
| `crates/collector` | サイトへの送信。間隔・上限・停止・再開をここだけで決める |
| `src-tauri` | 画面と上の3つをつなぐ |
| `src` | React の画面。`src/generated` の型は `cargo test` が書き出すので、手で直さない |

## 開発

Rust(stable)、Node.js 22.18 以上、Windows では Microsoft C++ Build Tools が必要です。

```powershell
npm install
npm run tauri dev
```

普段のデータと分けて試すときは、環境変数 `AUTORACE_DB` に DB ファイルの場所を指定します。開発版では、`AUTORACE_SITE` に `http://127.0.0.1:ポート` を指定すると、公式サイトの代わりに自分の PC の中の偽サーバーへ送ります。

```powershell
cargo test --workspace
cargo clippy --workspace --all-targets
npm test
npm run build
```

## 実際のデータの扱い

公式サイトの応答はリポジトリに入れません。テストは架空の選手名で作ったデータ(`crates/parse/src/fixtures.rs`)を使います。手元の応答で確かめたいときは `local-samples/responses.json` に `{"result/3/2026-12-26/1": {…}}` の形で置き、次を実行します。このフォルダは Git の対象外です。

```powershell
cargo test -p store -- --ignored --nocapture
```

## 方針

- 収益化しません。集めたデータも配りません。
- 公式サイトへのアクセスは、2秒以上の間隔、1日 2,000 件までです。断られたら止まり、勝手に巡回しません。
- インストールした版は、開いたときに、新しい版があるかを GitHub で一度だけ確かめます。
- 設計の理由と進め方は [docs/design.md](docs/design.md) にあります。

## ライセンス

[MIT](LICENSE)
