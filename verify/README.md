# verify/ — 検証入口（雛形）

本ディレクトリの入口は Issue #1 で用意し、**中身は Issue #4（branch `4`）で実装済み**
（MultiSlicer 分は #6）。設計の詳細は `docs/adr/ADR-0003-verification-plan.md`。

## 構成（Issue #4 実装後）

| path | 役割 | 実行環境 | 状態 |
| --- | --- | --- | --- |
| `golden/` | 固定入力と期待値（`make -C ref golden` で再生成、byte-identical。整数経路は完全一致、32bpp は事前定義許容差。実測は全51組 byte-exact） | ローカル / CI (ubuntu, `core.yml` が再生成 diff を検証) | **実行済み** |
| `aexlo/` | 旧SHA版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較する driver（`compare.rs`）と失敗分類（load/suite/timeout/mismatch） | CI: windows-latest + macos-26（`verify.yml` workflow_dispatch） | **入口実装済み・NOT_RUN**（SDK token 失効・バイナリ不可） |
| `ae-a8n/` | 実AE手順スクリプト（`verify-stretch.ts`）+ 期待結果（`expected-results.md`）。ae-a8n 経由のみ認定 | AE 入りの macOS/Windows ホスト | **入口実装済み・NOT_RUN**（本環境に AE なし） |
| `bench/` | criterion 結果（`results_2027_01_01.json` + 実行環境・コマンド・3実行の中央値/p95）。**改善否定的（回帰測定済み）** — 最終測定は `core.yml` bench job（静穐環境・workflow_dispatch gate付き、run 53126903172） | ローカル / CI (workflow_dispatch) | **ローカル計測済み・改善証明はCI待ち** |

## 現状の NOT_RUN（成功扱い禁止）

- aexlo 比較・実バイナリ全体性能: SDK secret `AE_SDK_DOWNLOAD_TOKEN` 失効中のため実行不可（ADR-0003 §失敗分類）。
- ae-a8n 実AE検証: 本環境（Linux x86_64）に AE ホストが存在しないため実行不可。
