# ADR-0001: aude-skills v0.21.0 採用（旧 project-init 0.3.0 からの移行）

- Status: Accepted（Issue #1 / branch `1`）
- Date: 2027-01-01（移行コミット時点。起点: 基準SHA `5c13a6d0edad8e7e3f9c51236c771e8a8274bfda` の main）

## 決定

開発基盤の Skill 群を **aude-skills v0.21.0**（tag `v0.21.0`, commit `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2`）に移行する。
**旧称 project-init は同一リポジトリ（rebuildup/aude-skills）の改名であり**、旧 PR #2 が導入した
「project-init 0.3.0」は移行記録として本 ADR に残し、lock は aude-skills v0.21.0 に張り替える。

## 採用版（証跡）

| 項目 | 値 |
| --- | --- |
| upstream | https://github.com/rebuildup/aude-skills |
| tag | `v0.21.0` |
| commit SHA | `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2` |
| 追従文書 | `PROMPT.ja.md`, `constitution/CONSTITUTION.md`, `organization/profiles/release-driven-solo.md`, `skills/skill-selection/SKILL.md` |
| lock | `skills-lock.json`（11 skill を commit pin で固定。Skill 実ファイルは `.gitignore` 対象外=コミットせず `bunx skills install --frozen-lockfile` で復元） |

外部 Skill `writing-discipline`（rebuildup/writing-skills, pin `15b4c08`）も導入した。

## 移行の内容

- 旧 PR #2（branch `1`, 旧 project-init 0.3.0 差分: AGENTS.md / constitution / profile / skills-lock.json 19 skill / mise.toml）は直接マージせず、**同じ branch `1` に移行コミットを追加**して更新した（force-push なし。旧コミット `14418fb`〜`f5e87cd` は PR 履歴に残る＝差分保全）。
- 旧 lock の project-init 由来 12 entry（`agent-delivery-estimation`, `design-refinement`, `herdr-runtime`, `interaction-discipline`, `linear-release-control`, `parallel-orchestration`, `policy-evaluation`, `sandbox-runtime`, `secrets-management`, `security-audit`, `security-maintenance`, `worktree-workflow`）は commit pin も hash も無く復元不能な stale entry のため削除した。旧 19 skill の採否は ADR-0002 に残す。
- `constitution/CONSTITUTION.md` / `organization/profiles/release-driven-solo.md` は aude-skills v0.21.0 実ファイルのコピー（冒頭に出典 comment を明記）。

## release branch 名の根拠（本 ADR に記録）

現行 CHANGELOG は **1.2.0**（2025-12-30）、PiPL の `AE_Effect_Version` も 1.2.0 系（PR #3 修正で `PF_VERSION(1, 2, 0, PF_Stage_DEVELOP, 0)` 相当の `589824` に整合）。
target version は次の minor = **1.3.0** とし、release branch を `release-1-3-0` とした（SUPERVISION §2「現行PiPL/CHANGELOGから次のminor」規約に準拠）。
ticket PR での version bump は行わない。`release-* -> main` 昇格・タグ・公開は user 承認待ち。

## 推移依存

- `bunx` (bun 1.4.5) / skills CLI 経由で Skill 実ファイルをインストール。実ファイルはコミットせず lock で再現（復元検証は Issue #1 コメントに証跡）。
- Skill 更新判断は `skill-selection` skill に routing。upstream の tag 更新時も lock の pin を明示的に更新する。
- 従う憲章・profile はコピー品のため、upstream 更新時は `skills update` ではなく再コピー＋差分レビューで追従する。

## 帰結

- CI は SDK 25.6 整合（build.yml 変更なし）＋ SDK 不要の core.yml を新設。
- 検証計画（局所試験 / aexlo / ae-a8n）は ADR-0003 に分離。
