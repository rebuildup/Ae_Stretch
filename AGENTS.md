# AGENTS.md — Ae_Stretch project dispatcher

## 目的と境界

- 本プロジェクトは After Effects エフェクトプラグイン `361do Stretch`（ソース `Stretch.cpp`、PiPL `StretchPiPL.r`、Win: `Win/`, Mac: `Mac/` + XcodeGen `plugins/Stretch/project.yml`）。
- 対象プラットフォーム: Windows (x64) + macOS (arm64/x86_64 universal)。対象 AE SDK: **25.6**（`rebuildup/my-ae-sdk-storage` release `sdk` のみ入手可能。26.5 は入手不可）。
- 描画コアは Rust `crates/`（workspace: render-core / render-ffi / bench）+ 参照 harness `ref/`（Issue #4、`docs/render-core-contract.md` が契約）。実SDKビルド手順は `docs/build-rust-core.md`（実SDK未compile検証の記録含む）。

## 正本とリリース状態

- 正本は GitHub（Issues / PRs / 実CI）。released state = 既定ブランチ `main`。
- active release branch: `release-1-3-0`（本ブランチ上で docs/CHANGELOG.md/PiPL/`Stretch.h` を 1.3.0 に bump済み。branch命名の根拠: `docs/adr/ADR-0001-aude-skills-adoption.md` §release branch）。
- ticket branch は Issue 番号のみ（`1`, `4`, `6`）。ticket PR の向き先は `release-1-3-0`。
- 既定ブランチへの昇格・タグ・公開は user 承認待ち（禁止）。

## bootstrap

```
mise install
mise run skills-bootstrap   # bunx skills add ... (skills-lock.json 復元)
mise run test:core           # Rust コア試験 + ref harness golden 再生成検証 + hostcheck（crates/ は Issue #4 で追加済み）
```

## 作業開始の流れ

1. Issue 番号と同じ名前の branch を作る（例: `4`）。
2. meaningful commit（英語、`<prefix>: <title>`）を積み、push して PR を出す（向き先 `release-1-3-0`）。
3. 変更に対応する局所検証のみ必須。重い検証は候補凍結後に集約（release-driven-solo 準拠）。
4. 一時出力は `.tmp/` 配下のみ。

## 実機・GUI 検証の境界

- 実 AE 検証は **ae-a8n 経由のみ認定**。未認定経路・fallback での成功扱いは禁止。
- 本環境（Linux x86_64）は AE・macOS・Windows ホストなし。実AE検証・実SDK compile は NOT_RUN と記録し、成功扱いしない。
- aexlo（ホスト外ロード・描画比較）は CI (windows-latest / macos-26 arm64) で実行する設計。SDK secret `AE_SDK_DOWNLOAD_TOKEN` が失効している間は実行不可 = NOT_RUN。

## Skill routing（能力ごとの担当）

| 能力 | Skill | 使う場面 | 手動起動 path |
| --- | --- | --- | --- |
| aude-skills 版確認・更新 | `skill-selection` | skills-lock.json の更新判断 | `.agents/skills/skill-selection/SKILL.md` |
| 判断返し・意思決定記録 | `engineering-decisions` | 仕様解釈の分岐・大規模変更の判断報告 | `.agents/skills/engineering-decisions/SKILL.md` |
| 文章を残す前の規律 | `writing-discipline` | Issue/PR/ADR本文執筆前 | `.agents/skills/writing-discipline/SKILL.md` |
| コード変更前 | `code-naming` + `system-quality` | Rust core 実装着手前 | `.agents/skills/code-naming/SKILL.md` |
| 正しさの保証 | `correctness-assurance` | golden/契約試験設計 | `.agents/skills/correctness-assurance/SKILL.md` |
| 品質ゲート | `quality-gate` | ticket PR land 判定 | `.agents/skills/quality-gate/SKILL.md` |
| GitHub 手順 | `github-delivery` | Issue/PR運用・land手順 | `.agents/skills/github-delivery/SKILL.md` |
| 障害復旧 | `agent-recovery` / `debug-execution` | CI失敗・作業中断からの復帰 | `.agents/skills/agent-recovery/SKILL.md` |
| オンボーディング | `onboarding` | 新規作業者の初期読み込み | `.agents/skills/onboarding/SKILL.md` |

- Skill 実ファイルはコミット対象外（`.gitignore`）。`skills-lock.json` から `bunx skills install --frozen-lockfile` で復元する。
- aude-skills 採用版: **v0.21.0**（commit `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2`）。
