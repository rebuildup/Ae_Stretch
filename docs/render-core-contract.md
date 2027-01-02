# 描画コア契約仕様 — 361do Stretch（Issue #4）

変更前の契約（旧AEP互換の基準）と、Rustコア移行後の C ABI 契約を固定する。
本書は SUPERVISION.md §5 の製品版。契約の機械的な固定は
`crates/render-core/tests/fixtures/contract.json` + `crates/render-core/tests/contract.rs`
（Rust）および `verify/golden/manifest.json` の `contract`（旧実装の実出力）にある。

## 1. プラグイン登録（PiPL / PluginDataEntryFunction2）

| 項目 | 値 | 出典 |
| --- | --- | --- |
| 登録名 | `Stretch` | `StretchPiPL.r` Name / `PF_REGISTER_EFFECT_EXT2` |
| match name | `361do Stretch` | 同上 |
| カテゴリ | `361do_plugins` | 同上 |
| entry point | `EffectMain` | 同上 |
| code version | 1.3.0（release-1-3-0 でbump。移行前基準は 1.2.0） | `Stretch.h` MAJOR/MINOR/BUG |
| AE_Effect_Version | 622593 = PF_VERSION(1,3,0,DEVELOP,1) = 0x00098001（bump前基準: 589824 = PF_VERSION(1,2,0,DEVELOP,0)） | `StretchPiPL.r` |
| PiPL version | 2.0 | 同上 |
| out_flags | 0x02000600（DEEP_COLOR_AWARE \| PIX_INDEPENDENT \| I_EXPAND_BUFFER） | PiPL / GlobalSetup 実出力 |
| out_flags2 | 0x08000080（SUPPORTS_THREADED_RENDERING \| REVEALS_ZERO_ALPHA） | 同上 |
| support URL | `https://github.com/rebuildup/Ae_Stretch` | 同上 |

GlobalSetup の実行時値は ref harness の manifest `contract` が PiPL リテラルと
一致することで相互検証される（out_flags=33555968, out_flags2=134217856）。
`my_version` は baseline 41813e7 の legacy snapshot（ref/legacy/、改変禁止）が出力する
bump前の 589824 のまま固定される（version bumpは release PR のみで行い、legacy
snapshot は改変しないため）。旧行の相互検証文（my_version=589824 と PiPL
リテラルの一致）は 1.3.0 bumpをもって過去の記録となり、以後は my_version
比較の対象外とする。

## 2. パラメータ（ParamsSetup / 旧AEP互換）

| index | 名称 | 型 | disk ID | 既定値 | 範囲 |
| --- | --- | --- | --- | --- | --- |
| 0 | Input | layer | — | — | — |
| 1 | Shift Amount | PF_Param_FLOAT_SLIDERX（PF_Precision_INTEGER） | 1 | 0 | valid 0..10000 / slider 0..500 |
| 2 | Anchor Point | PF_Param_POINT（16.16 fixed px） | 2 | (50, 50) | restrict_bounds=false |
| 3 | Angle | PF_Param_ANGLE（16.16 fixed deg） | 3 | 0° | — |
| 4 | Direction | PF_Param_POPUP | 4 | 1（Both） | Both / Forward / Backward |

disk ID は 1..4 の連番。旧AEPのキー・式・保存値の互換はこの並び・型・ID で保証する。

## 3. 深度対応とチャネル表現（横断裁定 2027-01-01 反映）

- **論理チャネル**: 4ch premultiplied（A, R, G, B）。
- **物理メモリ順**: AE ネイティブの `PF_Pixel { alpha, red, green, blue }` = **ARGB順**。
  swizzle禁止・bit互換。（当初 SUPERVISION にあった「BGRA」表記は廃止された横断裁定に
  従い、本契約では物理順を AE ネイティブとする。根拠: after-effects-sys 0.4.0 の
  実 SDK ヘッダ由来 bindings、`PF_PixelFormat_ARGB{32,64,128}`。）
- 深度: 8bpp `u8x4` / 16bpp `u16x4`（AE 0..=32768 スケール）/ 32bpp `f32x4`。premultiplied。
- **旧 Render() の深度 dispatch は world_flags のみ**（`PF_WorldFlag_DEEP`→16bpp、
  無ければ8bpp）。`PF_WorldFlag_DEEP` は 16bpc world のみに立つ（32bpc world は
  `PF_GetPixelFormat` で判別する仕様であり、旧実装はそれを呼ばない）ため、
  **32bpc world は 8bpp 経路で描画される既知欠陥**が残る。
  本Issueでは挙動を一切変更しない（bug-for-bug）。別Issue `docs/adr/ADR-0004` 参照。

## 4. 描画経路（変更前 → 変更後）

変更前:
`PF_Cmd_RENDER → Render → RenderGeneric<Pixel> → ProcessRowsBoth/Forward/Backward → SampleBilinear / FastRowSampler / BlendPixels`（std::thread 行並列、max 16）
（`SampleNearestNeighbor` は定義のみで描画経路では未使用 — dead code として記録、未ポート）

変更後:
`PF_Cmd_RENDER → Render（深度dispatch: world_flags そのまま） → RenderCore（SDK/単位変換を保持） → stretch_render_frame（Rust core）`
Rust core 内部で行並列（旧実装と同一の行分割: `min(16, hardware_concurrency)` スレッド、
`ceil(height/n)` 行/スレッド）と全サンプリングを実施。

ホスト層が保持する SDK 責務: `PF_CHECKOUT_PARAM`/`PF_CHECKIN_PARAM`（Anchor Point）、
angle `>> 16`、anchor `>> 16`、downsample 換算、`|shift| < 0.01` の `PF_COPY`、
`FrameSetup` のバウンディングボックス・origin、16384 上限検査、エラーの PF_Err 写像。

### カーネル定数（旧実装から不変）

`ALPHA_THRESHOLD=0.001` / `FEATHER_AMOUNT=0.5` / `EPSILON=0.001` /
`WEIGHT_THRESHOLD=0.999` / コピー閾値 `|effective_shift| < 0.01`（Both は 1/2 に
した**後**の値ではない点に注意 — 旧実装の処理順を維持） / 16bpp 上限 32768 /
最大寸法 16384 / スレッド上限 16。

### 方向セマンティクス

popup 1 = Both（実効シフトを 1/2）、2 = Forward、3 = Backward、
**その他の値は Backward**（旧実装の else 節を維持）。

## 5. C ABI（`stretch_render_frame`）

`crates/render-ffi/src/lib.rs`（共通FFI骨格準拠、AcParams のみ製品固有）:

```c
typedef struct AcGeometry { uint32 width; uint32 height; size_t row_bytes; } AcGeometry; // 16B
typedef struct AcBuffer   { uint8* ptr; AcGeometry geom; uint8 depth; } AcBuffer;        // 32B
typedef struct AcParams   { /* shift_amount, angle_deg, direction, anchor_x/y,
                              output_origin_x/y, input_width/height */ } AcParams;      // 36B
AcStatus stretch_render_frame(const AcParams*, const AcBuffer*, AcBuffer*, AcStatus*);
```

- `AcStatus`: Ok=0, NullArgument=1, InvalidGeometry=2, BufferTooSmall=3,
  UnsupportedDepth=4, Misaligned=5, Aliased=6, Overflow=7, Panic=8, Internal=9。
- 全呼び出しで ptr/幅/高さ/row_bytes/depth/バッファ長/整列(8:1, 16:2, 32:4byte)/
  別名（入出力同一）を検査。panic は catch_unwind で捕捉し境界を越えさせない。
  グローバル可変状態なし・フレーム間状態共有なし（並行実行試験で検証）。
- 行 pad は読み書きしない。stride は `>= width * pixel_size` なら任意（奇数含む）。
- 深度不一致（入力≠出力）は UnsupportedDepth。params の input 寸法と
  入力バッファ寸法の不一致は InvalidGeometry。
- **エラー符号の仕様例外（裁定 2027-01-01 許可）**: 幅/高さ >16384 に対し
  旧実装は `PF_Err_BAD_CALLBACK_PARAM`（516）を返した。本候補のホスト層は
  主要な >16384 経路を旧実装同様 516 で先に拒否するが、ホスト事前検査を
  通過した入力側寸法などの**全コア失敗は `PF_Err_INTERNAL_STRUCT_DAMAGED`（512）
  に写像する例外**が残る（到達困難経路。旧516との差は本候補の許容差異とする）。

## 6. 等価性検証（受入1）

- 期待値は旧実装 verbatim（`ref/legacy/`、baseline `41813e7`）を
  **`-ffp-contract=off` 固定**（横断裁定: GCC既定の縮約はプラットフォームで異なる。
  非縮約を参照契約とする）で compile した参照 harness が生成。
  `make -C ref golden` で再生成 byte-identical（CI が diff 検証）。
- 固定入力: 17条件（シフト0/微小/上限500、水平/垂直/斜め/負角度、全方向、
  画面外アンカー両側、奇数幅、半透明縁、最終行列、反例）× 深度8/16/32 ×
  余白付きstride・奇数stride・異原点・透過・downsample 2:1 含む = 51組。
- 8/16bpp: **完全一致（byte精度）**。32bpp: 事前定義許容差
  「max_abs_err ≤ 1e-6/ch, nonfinite = 0」（ref 反復ばらつき = 0 を確認済み）。
  **実測は全51組が byte-exact（max_abs_err=0, nonfinite=0）**。
- **プラットフォーム横断の bit 一致は旧実装の性質として保証外**（横断裁定:
  libm の sinf/cosf・FMA 縮約は環境で異なり得る。CI（ubuntu）と参照環境の一致は
  `make -C ref golden` の diff で固定される）。
- 新ホスト層+実Rust staticlib の E2E（`make -C ref hostcheck`）: 8/16bpp 32組が
  golden と byte 精度で一致（`EffectMain` 全経路）。

## 7. ビルド統合

Win: `Win/Stretch.vcxproj` の4構成に PreBuildEvent（cargo build --release -p
render-ffi、x64/ARM64 triple）と `render_ffi.lib` リンクを追加。
Mac: `plugins/Stretch/project.yml` に Rust ビルドフェーズ（両arch + lipo）と `-lrender_ffi`
（OTHER_LDFLAGS）を追加。手順と未compile検証の範囲は `docs/build-rust-core.md`。
Rust 側は `render-core`（純粋lib。workspace 内のテスト・bench からは **rlib** と
して直接参照）と `render-ffi`（ホスト連結用 **staticlib**、`crate-type =
["staticlib"]`）の2層構成で、ホストがリンクするのは staticlib のみ。

## 8. 検証入口

| 入口 | 実行環境 | 状態 |
| --- | --- | --- |
| `crates/` Rust 試験 + `make -C ref golden` 再生成diff + hostcheck | ubuntu CI（`core.yml`） | 実行可能（SDK不要） |
| criterion bench（Rust vs 旧FFI） | `core.yml` bench job（`workflow_dispatch` gate付き） | 改善判定の最終条件（ADR-0005。測定済み: 改善否定的・回帰） |
| aexlo 旧/新比較 | `verify.yml` aexlo job（win+mac） | **NOT_RUN**（SDK token失効・バイナリ不可） |
| ae-a8n 実AE検証 | AEホスト（mac/win） | **NOT_RUN**（本環境にAEなし） |
