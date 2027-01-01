# verify/aexlo — 旧版 vs 候補版の比較手順と期待結果（Issue #4 受入2）

`compare.rs` は [aexlo](https://github.com/potistudio/aexlo)（AEプラグインをホスト外で
ロード・描画する Rust crate）を使い、**旧SHA版と候補版のバイナリを別プロセスで**
ロードして同一入力を描画し、dump を差分比較する driver。

aexlo は **crates.io の `=0.4.0`（git tag v0.4.0 = d2cb2cf）にpin**（7製品共通裁定）。
`Cargo.lock` をコミット済みで、CI・手順とも `--locked` で実行する。fork/patchは不要。
aexlo版を変更する場合は金比較ファイルを作り直すこと。

## 実行環境（要件）

- Windows x64（`.aex`）または macOS arm64（`.plugin`）。Linux では稼働しない。
- Rust 1.99 以降（aexlo 要件）。
- 比較対象: 旧SHA と候補SHA でビルドしたプラグインバイナリ
  （`docs/build-rust-core.md` の手順。候補版は Rust staticlib リンク済みのもの）。
- バイナリは本リポジトリ外に置く（古い `.aex` が残った状態での判定を防ぐ）。

## 実行手順

```
cd verify/aexlo
cargo run --release --locked -- compare render /path/to/old/Stretch.aex   /tmp/old --timeout-secs 300
cargo run --release --locked -- compare render /path/to/new/Stretch.aex   /tmp/new --timeout-secs 300
cargo run --release --locked -- compare compare /tmp/old /tmp/new
```

macOS では `Stretch.plugin` を指定する。GitHub Actions からは
`.github/workflows/verify.yml` の `aexlo-compare` ジョブ（workflow_dispatch、
win + mac matrix）が同一手順を実行する。

## 期待結果（判定基準）

| 条件 | 期待 |
| --- | --- |
| 8/16bpp 全ケース（14ケース） | 旧版と候補版の dump が **完全一致**（unit-f32 RGBA 表現で byte 精度） |
| 32bpp 全ケース | 完全一致。ただし旧実装の32bpp経路は world_flags dispatch の既知欠陥（`docs/spec/render-core-contract.md`）で、**AE ホストと aexlo で world_flags の与え方が同じ場合のみ**比較が成立する。不一致が生じた場合は欠陥の帰結として分類し、本Issueの範囲では修正しない |
| 振る舞い（パラメータ読戻し） | set_param した値が checkout で読み戻せること（両版で同一） |

ケースは golden と同種（シフト0/上限、水平/垂直/斜め、画面外アンカー、全方向、
奇数幅、最終行列、負角度）× 深度 8/16/32。

## 失敗分類（exit code / summary.json）

| exit | 分類 | 意味 |
| --- | --- | --- |
| 0 | ok | 全ケース描画・完全一致 |
| 1 | usage | 引数誤り |
| 2 | load-failed | プラグインのロード失敗（バイナリ不良・PiPL 不備） |
| 3 | suite-unimplemented | aexlo が未実装の suite を旧/新いずれかが呼んだ（stub 不能） |
| 4 | timeout | watchdog による強制終了（1ケースが規定秒を超過） |
| 5 | mismatch | dump 差分あり（差分バイト数・先頭位置を報告） |
| 6 | compare-input-error | 比較入力（dump/meta）の欠損 |

`summary.json` にケース毎の失敗分類を記録する。

## NOT_RUN（現状）

本環境は Linux x86_64・AE ホストなし・プラグイン実バイナリビルド不可
（SDK token 失効）。上記手順は **実行されていない（NOT_RUN）**。
SDK token 復旧後に `verify.yml` の workflow_dispatch で実行する。
