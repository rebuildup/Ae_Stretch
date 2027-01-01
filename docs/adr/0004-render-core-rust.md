# ADR-0004: 描画コアを Rust（render-core / render-ffi）に移行する

- 日付: 2027-01-01
- 状態: 承認（Issue #4 実装に伴い採用）
- 決定者: 監督（横断設計）+ 実装サブエージェント
- 関連: `docs/spec/render-core-contract.md`, `docs/adr/0003-verification-plan.md`,
  `docs/build-rust-core.md`, SUPERVISION.md §5

## 背景

`361do Stretch` の描画カーネル（座標生成・補間）は `Stretch.cpp` の
`RenderGeneric` / `ProcessRowsBoth/Forward/Backward` / `SampleBilinear` /
`FastRowSampler` / `BlendPixels` に実装されており、AE SDK なしでは試験できない。
Issue #4 は「描画の主要処理を AE なしで試験できるライブラリに移す」ことを要求する。

## 決定

1. **Rust で実装する**（純粋lib `render-core` + C ABI `render-ffi`）。
   - 根拠: (a) SDK 依存を C ABI の内側に完全に排除でき、golden 等価試験・
     property 試験・失敗注入・並行実行試験を Linux CI で常時実行できる。
     (b) メモリ安全性（借用検査）でバッファ寿命・別名・範囲外アクセスを型で防止。
     (c) panic を catch_unwind で境界に閉じ込め、unwinding の境界越えを防げる。
     (d) Win/Mac の cargo が MSVC/Apple target を公式サポートし、staticlib として
     既存ビルド（vcxproj / XcodeGen）に段階的にリンクできる。
2. **Blood は不採用**。Issue 本文は「所有権と解放後アクセス防止の保証、FFI、
   対象OSでの再現ビルド・配布、出力と性能をRust案と比較し、保証を弱めず採用理由を
   ADRで示せる場合に限る。未確認ならRustで進める」とする。
   Blood は本環境で**未確認**（入手・実績の確認を行っていない）ため、
   比較可能な保証を示せず、採用理由を ADR に残せない。よって Rust を採用する。
3. **出力互換を最優先とし、アルゴリズム改良を行わない**。
   カーネルは旧実装の演算順・分岐構造をそのままポート（byte互換、§検証結果）。
   既存不具合（下記「記録した既存欠陥」）は修正しない。

## 検証結果（採用の裏付け）

- golden 等価: 51組（17条件×3深度。downsample 2:1 を含む）すべて byte-exact（8/16bpp 完全一致、
  32bpp も max_abs_err=0・nonfinite=0、許容差 1e-6 を満たす）。
- 新ホスト層 + 実Rust staticlib の E2E（hostcheck）: 32組 byte-exact。
- fmt/clippy(-D warnings)/test（debug+release）全green、並行・失敗注入試験 green。

## 記録した既存欠陥（本Issueでは修正しない → 別Issue候補）

1. **32bpc ルーティング**: 旧 `Render()` は `PF_WorldFlag_DEEP` のみで深度判定し、
   `PF_GetPixelFormat` を呼ばないため、32bpc world（DEEP 非設定）が 8bpp 経路で
   描画され出力が壊れる。新ホスト層はこの挙動を**そのまま維持**（bug-for-bug）。
   Rust core は depth 32 をサポートし golden で検証済みのため、dispatch 修正は
   ホスト側の小変更で別Issue化できる。
2. `SampleNearestNeighbor` が定義のみで未使用（dead code）。削除したカーネルと
   共に ref/legacy にのみ残る。

## 他案との比較

| 案 | 保証 | 再現ビルド・配布 | 出力互換の検証 | 判定 |
| --- | --- | --- | --- | --- |
| Rust（採用） | 借用検査 + catch_unwind + 試験一式 | cargo + 既存ビルド定義へのリンク手順（文書化済） | golden byte-exact 済み | 採用 |
| C++ のまま試験基盤追加 | 型での保証なし、SDK 依存のまま | 既存 | 同左は不可（SDKが必要） | 退ける |
| Blood | 未確認 | 未確認 | 未確認 | 保証比較ができないため不採用 |

## 成果物

`core/`（render-core / render-ffi / bench）、`ref/`（参照 harness + hostcheck）、
`verify/golden/`、`docs/spec/render-core-contract.md`、`docs/build-rust-core.md`。

## 参考

- SUPERVISION.md §5（描画コア共通契約）
- Issue #4 本文（実装契約・受 acceptance）
