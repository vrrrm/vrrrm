# Autorace Next(仮称)

オートレースのデータを自分の PC に集めて見る、趣味のデスクトップアプリです。開発中で、まだ収集はできません。

- 収益化しません。集めたデータも配りません。
- 公式サイトへのアクセスは、2秒以上の間隔、1日 2,000 件までに抑える設計です。
- 設計の理由と進め方は [docs/design.md](docs/design.md) にあります。

## 構成

| 場所 | 役割 |
|---|---|
| `crates/parse` | 応答の JSON を型に変える。通信も DB も使わない |
| `crates/store` | 原本と表を SQLite に保存する。表の定義は [0001_init.sql](crates/store/migrations/0001_init.sql) |
| `src-tauri` | 画面と上の2つをつなぐ |
| `src` | React の画面 |

## 開発

Rust(stable)、Node.js 20.19 以上または 22.12 以上、Windows では Microsoft C++ Build Tools が必要です。

```powershell
npm install
npm run tauri dev
```

普段のデータと分けて試すときは、環境変数 `AUTORACE_DB` に DB ファイルの場所を指定します。

```powershell
cargo test -p parse -p store
cargo clippy --workspace --all-targets
npm run build
```

## 実際のデータの扱い

公式サイトの応答はリポジトリに入れません。テストは架空の選手名で作ったデータ(`crates/parse/src/fixtures.rs`)を使います。手元の応答で確かめたいときは `local-samples/responses.json` に `{"result/3/2026-12-26/1": {…}}` の形で置き、次を実行します。このフォルダは Git の対象外です。

```powershell
cargo test -p store -- --ignored --nocapture
```

## ライセンス

[MIT](LICENSE)。一部は [nobrakeeeeeeee](https://github.com/nobrakeeeeeeee/nobrakeeeeeeee) を元にしています。
