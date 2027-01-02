# verify/ae-a8n — 実AE検証手順と期待結果（Issue #4 受入2）

実 After Effects の検証は **ae-a8n 経由のみ認定**（未認定経路・fallback禁止）。
本環境（Linux x86_64・AEホストなし）では実行不可 = **NOT_RUN**。

## 事前準備（実施者向け）

1. AE が入った macOS / Windows ホストで `npx @ido-bata/ae-a8n doctor` を実行し、
   blocker をすべて解消する（GUI設定・スクリプト許可など。doctor が指示する）。
2. **旧版**プラグインで作成済みのプロジェクト（エフェクト適用・パラメータ保存済み）を
   用意し、**コピー**を作成する（利用者のプロジェクトを変更しない）。
3. **候補版**プラグイン（Rust core リンク済み）を AE のプラグインフォルダへ
   インストールする（`docs/build-rust-core.md`）。

## 実行

```
npm install @ido-bata/ae-a8n
node --experimental-strip-types verify/ae-a8n/verify-stretch.ts /path/to/copy.aep
```

スクリプトは comp「Main」の layer「Solid 1」にエフェクトを適用する前提
（プロジェクトの構成が異なる場合は事前に合わせること）。

## 期待結果

| 検査 | 期待 |
| --- | --- |
| パラメータ存在（4件） | `Shift Amount`(float 0..10000, default 0) / `Anchor Point`(point, default 50,50) / `Angle`(angle, default 0) / `Direction`(popup Both/Forward/Backward, default 1) が一致 |
| 値の読戻し | 旧AEPに保存した値がそのまま読める（disk ID 1-4・順序・型の互換） |
| 描画: shift0 | 出力サイズ = 入力と同一（拡張なし） |
| 描画: upper (shift 500, angle 90, Both) | 出力が左右に約250pxずつ拡張される（PF_OutFlag_I_EXPAND_BUFFER） |
| 描画: horiz/vert/diag/diag-negative | 各条件でフレーム PNG が生成され、旧版の出力と目視または画像diffで一致 |
| Direction 切替 | 1..3 の全選択肢でエラーなく描画 |
| PNG | 高深度の判定には使わない（判定は生値/dump 主義） |

失敗した場合は失敗分類（値読戻し不能 / 描画エラー / 出力サイズ不一致 / 画像差分）を
記録し、`docs/adr/ADR-0003-verification-plan.md` の分類に従って報告する。

## 判定上の注意

- 32bpp プロジェクトでの描画は、旧実装の深度 dispatch の既知欠陥
  （`docs/render-core-contract.md` §3「深度対応とチャネル表現」の
  world_flags に関する記載、および `docs/adr/ADR-0004` 所収の既知欠陥 #1）により
  旧版・候補版とも 8bpp経路で描画される。**候補版は旧版と同一挙動であること**が
  受入条件（挙動変更・修正は別Issue）。
- ae-a8n の保証境界は同パッケージの verification 文書を参照すること
  （スクリプト呼出経路は macOS で実績あり、GUI 経路は実験的）。

## NOT_RUN 記録テンプレ

```
date: <実施日>
host: <OS / AE バージョン>
command: node --experimental-strip-types verify/ae-a8n/verify-stretch.ts <copy.aep>
result: <total / failed>
screenshots: <パス>
```
