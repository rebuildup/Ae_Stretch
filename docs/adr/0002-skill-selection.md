# ADR-0002: Skill selection（能力→担当表・見送り理由）

- Status: Accepted（Issue #1 / branch `1`）

## 決定

aude-skills v0.21.0 より 10 skill、外部 (rebuildup/writing-skills) より 1 skill を採用する。
選定は SUPERVISION（7製品横断設計）の共通導入リストに準拠し、本製品 Ae_Stretch の作業特性
（AE effect plugin / C++ホスト層＋今後の Rust render-core / 実機AE検証は外部ホスト必須）に照らして確認した。

## 能力→担当表

| 能力 | Skill | 使う場面（本製品） | 見送り/備考 |
| --- | --- | --- | --- |
| 命名・構造規律 | `code-naming` | Rust render-core 実装着手前 | — |
| 設計品質 | `system-quality` | コア/FFI 設計レビュー | — |
| GitHub 運用 | `github-delivery` | Issue/PR/land 手順 | — |
| 意思決定記録 | `engineering-decisions` | ADR 要否の判断返し | — |
| 正しさ保証 | `correctness-assurance` | golden/契約/失敗注入試験設計 | — |
| 品質ゲート | `quality-gate` | ticket PR land 判定（SUPERVISION §6 相当） | — |
| 復旧 | `agent-recovery` | CI失敗・作業中断からの復帰 | — |
| デバッグ | `debug-execution` | 試験失敗の切り分け | — |
| オンボーディング | `onboarding` | 新規作業者の初期読み込み | — |
| Skill 選定 | `skill-selection` | aude-skills 版確認・更新判断 | — |
| 文章規律 | `writing-discipline`（外部） | Issue/PR/ADR 本文執筆前 | rebuildup/writing-skills より pin 導入 |

## 見送った旧 project-init 系 skill と理由

旧 PR #2 の lock にあった project-init 0.3.0 由来のうち、採用リストに入らないものは移行対象外とした。

| Skill | 見送り理由 |
| --- | --- |
| `agent-delivery-estimation` | 横断設計で未採用。見積もり運用は監督側で実施 |
| `design-refinement` | 本製品は描画コア契約（SUPERVISION §5）固定のため反復設計更新を前提としない |
| `herdr-runtime` / `sandbox-runtime` | 実行環境は Vibe sandbox＋CI に固定。runtime 選定の裁量なし |
| `interaction-discipline` | user とのやり取りは監督経由に限定 |
| `linear-release-control` | 本リポジトリは GitHub Issue/PR 主体。専用リリース管理ツール運用なし |
| `parallel-orchestration` | 単一サブエージェント運用（release-driven-solo） |
| `policy-evaluation` | 横断 policy は SUPERVISION.md に集約済みで固定 |
| `secrets-management` / `security-audit` / `security-maintenance` | secret 運用は user 操作（token 更新）に限定され、リポジトリ内での鍵運用なし |
| `worktree-workflow` | worktree 要件は監督側で管理（Vibe worktree） |

## 推移依存

- 採用 11 skill は `skills-lock.json` で pin（aude-skills: `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2` / writing-skills: `15b4c08`）。
- 手動起動 path 一覧は `AGENTS.md` の担当表に集約。
