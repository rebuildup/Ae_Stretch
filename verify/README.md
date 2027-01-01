# verify/ — 検証入口（雛形）

本ディレクトリは Issue #1（基盤整備）で**入口のみ**を用意する。
中身の実装は後続 Issue #4 / #6（branch `4` / `6`）で行う。設計の詳細は
`docs/adr/0003-verification-plan.md` を参照。

## 構成

| path | 役割 | 実行環境 | 実装Issue |
| --- | --- | --- | --- |
| `golden/` | 固定入力と期待値（ref harness 生成, raw dump + manifest.json。整数経路は完全一致、浮動小数は事前定義許容差） | ローカル / CI (ubuntu) | #4 / #6 |
| `aexlo/` | 旧SHA版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較する driver と失敗分類（未実装 suite / stub / timeout） | CI: windows-latest + macos-26 arm64（workflow_dispatch） | #4 / #6 |
| `ae-a8n/` | 実AE手順スクリプト（旧版プロジェクトコピーを開き値読戻し・変更・描画・固有条件確認）。ae-a8n 経由のみ認定 | AE 入りの macOS/Windows ホスト | #4 / #6 |
| `bench/` | criterion 結果（`results-<date>.json` + 実行環境・コマンド） | ローカル / CI | #4 / #6 |

## 現状の NOT_RUN（成功扱い禁止）

- aexlo 比較・全体性能: SDK secret `AE_SDK_DOWNLOAD_TOKEN` 失効中のため実行不可（ADR-0003 §失敗分類）。
- ae-a8n 実AE検証: 本環境（Linux x86_64）に AE ホストが存在しないため実行不可。
