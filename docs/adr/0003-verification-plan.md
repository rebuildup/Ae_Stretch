# ADR-0003: 検証計画（局所試験 / aexlo / ae-a8n・NOT_RUN 基準）

- Status: Accepted（Issue #1 / branch `1`）

## 目的と境界

Issue #1（基盤整備）は検証**入口**を整備する。中身（golden 生成・aexlo driver・ae-a8n 手順の実証）は
後続 Issue #4 / #6（branch `4` / `6`）で実装する。基盤整備だけでは #4 を閉じない。

## 3 層の検証入口

| 層 | 場所 | 実行環境 | 対象 | 本環境での可否 |
| --- | --- | --- | --- | --- |
| 局所試験 | `core/` workspace + `.github/workflows/core.yml` | ubuntu-latest（Rust stable）/ ローカル | fmt / clippy / unit / contract / 並行 / 失敗注入 / golden | **実行可**（core/ 追加後） |
| ホスト外比較 | `verify/aexlo/` | CI: windows-latest + macos-26 arm64（workflow_dispatch） | 旧SHA版と候補版の .aex/.plugin を別プロセスでロードし同一入力描画・差分比較 | **NOT_RUN**（SDK secret 失効中） |
| 実AE検証 | `verify/ae-a8n/` | AE 入りの macOS/Windows ホスト（ae-a8n 経由のみ認定） | 旧版プロジェクトコピーを開き値読戻し・変更・描画・固有条件確認 | **NOT_RUN**（ホストなし） |

### 局所試験（core.yml・SDK 不要）

- ubuntu-latest, Rust stable（初回 `rustup default stable`）。
- `cargo fmt --check` / `cargo clippy -- -D warnings` / `cargo test --workspace` /
  `cargo test --workspace --release`（release は参照 harness の golden 再生成と一致確認を兼ねる）。
- push / PR で常に走る。重量 bench と aexlo 比較は workflow_dispatch のみ。
- `core/` は後続 PR（Issue #4/#6）で追加されるため、本 PR 時点では workflow 内に
  `core/Cargo.toml` がない場合の skip 条件をコメントとして明示してある。

### aexlo 比較（verify/aexlo/）

- 旧SHA版と候補版のプラグインバイナリを別プロセスでロードし、同一入力の描画差分を取る driver（Rust or TS）。
- 失敗分類: 未実装 suite / stub 検出 / timeout / その他を区別して報告する。
- CI 実行は workflow_dispatch（win+mac matrix）。実バイナリ build に SDK が必要なため
  `AE_SDK_DOWNLOAD_TOKEN` 更新まで実行不可。

### ae-a8n 実AE検証（verify/ae-a8n/）

- 実AE手順スクリプト: 旧版プロジェクトを開き、パラメータ値の読み戻し・変更・描画結果・固有条件を確認。
- ホスト要件・実行コマンド・期待結果を `verify/ae-a8n/` 配下に docs 化する（Issue #4/#6）。
- 未認定経路（手動GUI観察等の fallback）での成功扱いは禁止。

## SDK 入回りの確定事実と失敗分類（証跡）

1. 許諾済み SDK は `rebuildup/my-ae-sdk-storage` release `sdk`
   （`AfterEffectsSDK_25.6_61_{win,mac}.zip`）のみ。**SDK 26.5 は入手経路に存在しない。**
2. CI（`build.yml`）の SDK 取得は secret `AE_SDK_DOWNLOAD_TOKEN` が無効化されており失敗する。
   Ae_Stretch run `53090647126` で確認済み:
   - エラー: `Download After Effects SDK (Mac)` → `Error: Failed to fetch release information`（exit 1）
   - **「SDK 入手失敗」（token 失効が原因。リリース自体は存在する）と「コンパイル失敗」は別物**であり、
     コンパイルには到達していない。このため SDK 26.5 要求（旧 PR #3）は「入手不可」で解消不能とし、
     **CI は SDK 25.6 整合のまま維持**する。
3. token 更新は user 操作のみ可能。更新後は build.yml が動く前提の手順を docs に残す（docs/macos-sdk.md 参照）。
4. SDK 本体・資格情報はコミットしない。

## NOT_RUN 基準（成功扱い禁止）

以下に該当する検証は必ず NOT_RUN として明記し、成功として扱わない:

1. 実 AE でのロード・適用・描画（ae-a8n）: 本環境は Linux x86_64・AE ホストなし。
2. 実 SDK を用いる C++ compile（Win vcxproj / Mac XcodeGen）: SDK 無し。
   C++ 変更（PiPL version 修正等）は **「レビュー済み・未compile検証」** と明記し、core.yml の Rust 側検証と分けて証跡化する。
3. aexlo による旧版/候補バイナリ比較・全体性能測定: SDK secret 失効中のため実行不可。
   実施は token 更新後の CI / workflow_dispatch による。
4. 重量 bench（criterion）: 候補凍結後に集約実行する設計。基盤PR時点では対象コードなし。

## 旧版再現手順

- 旧版比較元: 基準SHA `5c13a6d0edad8e7e3f9c51236c771e8a8274bfda`（branch `main`）。
- golden 期待値は ref harness（`ref/`・旧 `.cpp` の描画関数を AE 型スタブで compile）のリリースビルドで生成し、
  manifest に SHA・深度・条件・生成コマンドを記録する（Issue #4/#6）。

## SDK 25.6 整合

- `build.yml` の `sdk_file: AfterEffectsSDK_25.6_61_{win,mac}.zip` は現行の入手経路と整合するため変更しない。
- 旧 PR #3 由来の macOS build 基盤（project.yml / scripts/ae-macos.sh / docs/macos-sdk.md）は
  SDK 参照を 25.6 表記に整えて折り込む（詳細は PR 本文の採否表）。
## runner 移行記録（macos-14 → macos-26）

- GitHub Actions の `macos-14` runner label は **2026-11-02 に retire 済み**。
  `build.yml` は `macos-26`（arm64）+ Xcode **26.6** pin に移行済み
  （移行commit: `41813e7653c509fe22a1fc435b57f56f6c10df0d`）。
- 情報源（2027-01-01 確認）:
  - https://github.com/actions/runner-images/issues/13518
  - https://github.com/actions/runner-images/issues/15456
- 本ADR・AGENTS.md・verify/README.md の runner 表記も `macos-26` に統一した。
