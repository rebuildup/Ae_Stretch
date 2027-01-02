# ref/ — 旧実装参照 harness（Issue #4, SUPERVISION.md §5.3）

旧 `Stretch.cpp` の描画パイプライン（`FrameSetup` → `Render` → `RenderGeneric` →
`ProcessRowsBoth/Forward/Backward` → `SampleBilinear` / `FastRowSampler` / `BlendPixels`）
を**改変なしで** compile し、固定入力に対する期待値を生成する。

## 構成

| path | 役割 |
| --- | --- |
| `legacy/Stretch.cpp`, `legacy/Stretch.h`, `legacy/Stretch_Strings.cpp` | 基盤SHA `41813e7653c509fe22a1fc435b57f56f6c10df0d`（branch `1` HEAD, Issue #4 着手時点）からの verbatim snapshot。改変禁止。 |
| `external/adobe-sdk-stubs/*.h` | AE SDK ヘッダの最小 stub（下記リスト） |
| `harness.cpp` | golden 生成機。AE ホストをエミュレートし `verify/golden/` に raw dump + `manifest.json` を出力 |
| `reflib.cpp` | 旧カーネルの C ABI wrapper（bench 用: `stretch_ref_render`） |
| `Makefile` | `make -C ref`（-O2 build）/ `make -C ref golden` |

## ビルド・再生成

```
make -C ref                      # ref_harness + libstretch_ref.a (-O2)
make -C ref golden               # ../verify/golden/ を再生成（committable）
make -C ref golden GOLDEN_OUT=.tmp/golden-check   # scratch 再生成 → diff 検証
```

`manifest.json` の `baseline_sha` / `legacy_sources`（git blob SHA）は snapshot 時点の
固定値のため、再生成は環境によらず（little-endian x86-64 / glibc 2.28+ で sinf/cosf が
正確に丸められる限り）byte-identical になる。CI（core.yml）は scratch 再生成と
committed golden の diff で再現性を検証する。

## AE ホスト・エミュレーションのモデル化（harness.cpp）

1. `PF_Cmd_FRAME_SETUP` を旧 `FrameSetup` に渡し、出力サイズと `origin` を得る。
   `FrameSetup` が `out_data.width` を設定しない場合（実効シフト < 0.01 の早期 return）、
   ホスト既定（出力 = 入力と同サイズ、origin 0）を適用する。
2. 出力バッファを `width*px + out_pad` の行長で zero-fill して確保し、
   `in_data->output_origin_x/y = out_data->origin.h/v` を設定して描画する
   （旧カーネルは `in_data->output_origin_*` を「出力原点の入力座標系への拡張量」
   として消費する。ホスト層もこれをそのまま FFI へ渡すため解釈は一貫）。
3. 深度ルーティングは旧 `Render()` のまま: `PF_WorldFlag_DEEP` → `RenderGeneric<PF_Pixel16>`、
   無ければ `RenderGeneric<PF_Pixel>`。**32bpc のみ**、旧 dispatch は float 経路を選択しない
   （下記「32bpc 観察」）ため、同一 verbatim カーネルの `RenderGeneric<PF_PixelFloat>`
   を直接呼ぶ。kernel テンプレートは `PixelTraits<PF_PixelFloat>` を元から持つ。
4. 各ケース 2 回描画して byte 単位で一致することを確認（反復ばらつき = 0 の記録）。

## stub 置換リスト（実SDK呼び出しの代替箇所）

カーネル本体（`ProcessRows*`, `SampleBilinear`, `FastRowSampler`, `BlendPixels`,
`PixelTraits`, `StretchRenderContext`）は純粋バッファ関数で suite 呼び出しを含まない
（監督確認済み）。suite/host 呼び出しは以下の stub で代替する:

| 旧コードの呼び出し | stub | 代替内容 |
| --- | --- | --- |
| `PF_CHECKOUT_PARAM(in_data, STRETCH_ANCHOR_POINT, ...)` | `entry.h` | `stretch_ref_anchor_x/y_fixed` グローバル（harness が設定）から `u.td.x/y_value` へ転写。他フィールドは呼び出し元の `AEFX_CLR_STRUCT` 通り 0 |
| `PF_CHECKIN_PARAM(in_data, &param)` | `entry.h` | 常に `PF_Err_NONE` |
| `PF_COPY(input, output, nullptr, nullptr)` | `entry.h` | `min(src,dst)` 幅のピクセル列を `rowbytes` に従って行コピー。行 pad は書かない。`stretch_ref_pixel_bytes` が 0 の時は `PF_WorldFlag_DEEP` から 4/8 バイトを導出（旧 `Render()` dispatch と同じ規則） |
| `AEGP_SuiteHandler::ANSICallbacksSuite1()->sprintf`（About） | `AEGP_SuiteHandler.h` | `vsnprintf` 実装を返す。golden/bench 経路では未使用 |
| `PF_ADD_FLOAT_SLIDERX / PF_ADD_POINT / PF_ADD_ANGLE / PF_ADD_POPUP`（ParamsSetup） | `Param_Utils.h` | コンパイルのみ（何もしない）。`out_data->num_params = STRETCH_NUM_PARAMS` は本物のコードが設定し、harness が manifest の `contract` に記録 |
| `PF_REGISTER_EFFECT_EXT2`（PluginDataEntryFunction2） | `entry.h` | 常に `PF_Err_NONE`（ホスト registry は存在しない。golden/bench 経路では未使用） |
| `STR(id)` → `GetStringPtr`（String_Utils.h 宣言） | — | 旧 `Stretch_Strings.cpp` をそのまま compile （代替なし、実物を使用） |
| SDK 型・定数（`PF_Pixel` 等） | `AE_Effect.h` | 実 SDK と同一のメモリレイアウト・値を使用（根拠は下記） |

stub 型の根拠: `after-effects-sys` 0.4.0（実 SDK ヘッダから bindgen 生成）の bindings。
特に:

- `PF_Pixel` / `PF_Pixel16` / `PF_PixelFloat` のフィールド順は **alpha, red, green, blue
  （メモリ順 = ARGB）**。SUPERVISION.md §5.2 の「BGRA」表記と異なるが、実 SDK 構造体が
  正であるため ARGB を採用し、`docs/render-core-contract.md` に記録した。
- `PF_WorldFlag_DEEP = 1`（16bpc world のみ。32bpc は `PF_GetPixelFormat` で判別する
  仕様であり、aexlo の `pixel/layer.rs` も同一コメントを持つ）。
- エラー値（`PF_Err_INTERNAL_STRUCT_DAMAGED=512` 等）、out flags 値は bindings と同一。

## 32bpc 観察（既存不具合候補・本Issueでは修正しない）

旧 `Render()` は `PF_WorldFlag_DEEP` のみで深度を判別する。32bpc world は DEEP を
持たない（上記）ため 8bpp 経路で描画され、出力が壊れる可能性がある。これは
「既存不具合の修正は行わない（別Issue化）」の対象として記録する。
golden の 32bpp 期待値は、旧カーネルのテンプレートを `PF_PixelFloat` で直接
インスタンス化したもの（カーネル作者が用意した float 対応コード経由）であり、
旧 dispatch 経路の 32bpp 出力とは一致しない点に注意。

## hostcheck（新ホスト層 E2E 検証）

```
make -C ref hostcheck    # 要: cd core && cargo build --release -p render-ffi
```

新ホスト層 `../Stretch.cpp`（stub SDK 対象に compile）と**実 Rust staticlib**
`target/release/librender_ffi.a` をリンクし、`EffectMain` の
FRAME_SETUP→RENDER 全経路で golden（8/16bpp・32組）と byte 精度で比較する。
旧実装と新ホスト+Rustコアが完全一致することを、SDK 無し環境で検証する入口。
32bpp は旧 dispatch が float 経路を選択しないため hostcheck の対象外
（Rust golden 試験が core レベルで検証）。
