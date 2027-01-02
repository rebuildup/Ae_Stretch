# Rust 描画コアのビルド・リンク手順（Issue #4）

描画カーネルは Rust (`crates/` workspace) に一元化され、C ABI
`stretch_render_frame`（crate `render-ffi`）経由で各ホストプラグインから呼ばれる。
旧カーネルコード（`ProcessRows*` / `SampleBilinear` / `FastRowSampler` /
`BlendPixels` / `StretchRenderContext`）は `Stretch.cpp` から削除済み
（重複実装防止。旧実装の正は `ref/legacy/` に snapshot）。

> **未compile検証の明記**: 本環境（Linux x86_64・AE SDK なし）では実SDKでの
> プラグインビルドを実行できない。本書の手順と `Stretch.cpp` / `Stretch.h` /
> `Win/Stretch.vcxproj` / `plugins/Stretch/project.yml` の変更は**レビュー済み・実SDK未compile検証**。
> 検証済みの範囲は次のとおり:
>
> - `Stretch.cpp` は AE stub (`external/adobe-sdk-stubs/`) 対象に **警告ゼロで compile 成功**
>   （`g++ -O2 -std=c++17 -ffp-contract=off -Wall -Wextra`）。
> - 新ホスト層 + 実 Rust staticlib をリンクした E2E 検証 `make -C ref hostcheck`
>   が golden 32組（8/16bpp・全ケース）と byte 精度で一致
>   （`ref/hostcheck.cpp`。SDK 依存部分のみ stub 差し替え）。
> - ABI サイズは `Stretch.cpp` の `static_assert` と Rust 側テストの両面で固定
>   （`AcGeometry`=16 / `AcBuffer`=32 / `AcParams`=36 バイト、x64）。
>
> 実SDKでの compile は SDK token 復旧後の CI（`build.yml`）で実施する（NOT_RUN の記録は
> `docs/adr/ADR-0003-verification-plan.md` 参照）。

## 共通の前提（両プラットフォーム）

```
rustup default stable
```

ワークスペースは `crates/`（`render-core` 純粋lib + `render-ffi` staticlib/cdylib）。
ホストが必要とするのは **staticlib** のみ:

```
cargo build --release -p render-ffi
```

検証（SDK 不要・CI `core.yml` と同じ）:

```
cargo fmt --check
cargo clippy --workspace -- -D warnings
cargo test --workspace
cargo test --workspace --release
make -C ref && make -C ref golden && make -C ref hostcheck
```

## Windows（`Win/Stretch.vcxproj`）

4 構成（Debug/Release × x64/ARM64）それぞれに以下を追加済み:

1. **PreBuildEvent**: `cd /d $(ProjectDir).. && cargo build --release -p render-ffi --target <triple>`（workspace root）
   - x64: `x86_64-pc-windows-msvc` / ARM64: `aarch64-pc-windows-msvc`
2. **Link**:
   - `AdditionalLibraryDirectories` に `$(ProjectDir)..\target\<triple>\release`
   - `AdditionalDependencies` に `render_ffi.lib`

事前に Rust ターゲットの追加が必要（一度だけ）:

```
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
```

MSVC と Rust のリンカ設定は cargo の `x86_64-pc-windows-msvc` 既定（MSVC ABI）で整合する。
ビルドマシンに `cargo`（PATH）が必要。

## macOS（XcodeGen `plugins/Stretch/project.yml`）

`targets.Stretch.preBuildScripts` に Rust ビルドフェーズを追加済み:

1. `cargo build --release -p render-ffi --target aarch64-apple-darwin`
2. `cargo build --release -p render-ffi --target x86_64-apple-darwin`
3. `lipo -create` で `target/universal/release/librender_ffi.a` を生成

リンクは `OTHER_LDFLAGS = -lrender_ffi` と
`LIBRARY_SEARCH_PATHS = $(SRCROOT)/target/universal/release` で解決する。

事前に Rust ターゲットの追加が必要（一度だけ）:

```
rustup target add aarch64-apple-darwin x86_64-apple-darwin
```

## C ABI の境界（責務分離）

| ホスト層（`Stretch.cpp`）に残すもの | Rust コア（`render-ffi`）の責務 |
| --- | --- |
| SDK 呼び出し（`PF_CHECKOUT_PARAM` / `PF_CHECKIN_PARAM` / `PF_COPY`） | バッファ検証（長さ・stride・整列・別名・overflow） |
| パラメータ単位変換（angle `>> 16`、anchor `>> 16`、downsample 換算） | 深度別カーネル（8/16/32bpp ARGB） |
| `world_flags` による深度判定（旧実装のまま） | panic の catch_unwind 境界（`AcStatus_PANIC`） |
| `FrameSetup`（バウンディングボックス・origin） | 行並列化（旧実装と同じ分割） |
| エラーの PF_Err への写像 | ステータス返却（`AcStatus`） |

ホストが渡す `AcParams.shift_amount` は downsample 換算後・Both の 1/2 は
コア内で行う（旧 `RenderGeneric` の処理順を維持）。
