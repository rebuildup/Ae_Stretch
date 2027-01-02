# Changelog

All notable changes to this project will be documented in this file.

## [1.3.0] - 2027-01-01

### Added

- aude-skills v0.21.0 基盤移行（commit `1f0a4c5a33ad1a9d7294b98f1b15afc1de375df2` pin・`skills-lock.json`、CONSTITUTION/profile コピー、ADR-0001/0002、AGENTS.md dispatcher）（PR #2）
- 検証入口の整備: `verify/`（golden / aexlo / ae-a8n / bench）、`docs/adr/ADR-0003-verification-plan.md`（局所試験 / aexlo / ae-a8n の入口・対象・失敗分類・NOT_RUN 基準）（PR #2）
- Rust 描画コア `crates/`（workspace: render-core / render-ffi）+ 旧実装参照 harness `ref/`（PR #5）
- `docs/render-core-contract.md`（登録名・match name・パラメータ表・深度・経路・C ABI 契約の固定）と契約fixture（`contract.json` + `contract.rs`）（PR #5）
- golden 等価試験 51 組（8/16/32bpp・余白付き stride・異原点・透過・反例を含む固定入力、raw dump + manifest.json 主義）（PR #5）
- `docs/adr/ADR-0004-render-core-rust.md`（Rust 採用根拠）・`docs/adr/ADR-0005-optimization-targets.md`（主要負荷・目標・実測）（PR #5 / #9）
- `.github/workflows/core.yml`: SDK 不要の Rust コア試験 CI（fmt / clippy / test / aarch64 cross-check）（PR #5、aarch64 cross-check は PR #9）

### Changed

- 描画主要処理を C++ から Rust render-ffi（`stretch_render_frame` C ABI）へ置換。ホスト層は SDK 呼び出し・リソース寿命のみ保持（PR #5）
- 性能是正ラウンド 1〜4（サンプラのインライン化・ステージングコピー削除・branchless clamp・d8 SSE4.1 4画素ブロック経路。byte-exact 契約は同値試験で維持）（PR #9）
- 性能受入の一次指標を決定論的 cachegrind Ir 比へ切替（監督裁定。GitHub-hosted runner の時間比はノイズフロア ±25% 超で決定不能のため）（PR #9）

### Fixed

- Ir 基準で PR #5 由来の性能回帰を解消（heavy d8 −14.6% / d16 +0.3% / d32 +5.5%、light は大幅改善）（PR #9）

### Performance

- 決定論的 Ir 比（head vs ref、cachegrind 20 iters、`verify/bench/results_2027_01_01-ci-round4.json` 参照）: heavy d8 **0.8536** / d16 **1.0031** / d32 **1.0547**（既知制限） / light 1080p **0.7324** / light 4K **0.8947**
- 時間比 CI bench は runner ノイズフロア（±25% 超）のため決定不能（参考値として記録のみ）

### Compatibility

- golden 51 組 byte-exact（8/16/32bpp 全深度対応・余白付き stride・異原点・透過含む）
- 旧 AEP 互換を維持: パラメータ順序・disk ID・match name（`361do Stretch`）・PiPL 登録名（`Stretch`）・既定値・範囲は不変（契約fixtureで固定）
- PiPL version bump: `AE_Effect_Version` 589824 → 622593（PF_VERSION(1,3,0,DEVELOP,1)）。登録系の値は不変

### Known Issues

- 32bpc world が 8bpp 経路で描画される既存欠陥を bug-for-bug で維持（Issue #7。深度 dispatch 修正は別PR）
- 実バイナリビルド・aexlo 旧新比較・実AE検証（ae-a8n）は SDK token 失効・実機不在のため NOT_RUN（Issue #8。成功扱いしない）
- 時間比の ≤1.05 受入判定は runner ノイズフロアのため決定不能（Ir 比へ切替済み・監督裁定）

## [1.2.0] - 2025-12-30

### Added
- Multi-threaded row processing support for improved rendering performance
- Fast path for integer coordinate sampling to skip expensive interpolation
- `PF_OutFlag2_REVEALS_ZERO_ALPHA` flag for proper alpha transparency handling
- `PF_OutFlag_I_EXPAND_BUFFER` flag with FrameSetup callback for dynamic output buffer expansion
- `PF_OutFlag2_SUPPORTS_THREAD_RENDERING` flag for thread-safe rendering

### Changed
- Optimized SampleBilinear with pre-computed values and inverse multiplication
- Replaced unchanged area pixel sampling with SampleBilinear function
- Added input image boundary handling and transparent pixel fill
- Refactored buffer expansion calculation to account for angle, anchor point, and downsampling
- Updated AE_Effect_Global_OutFlags_2 for smart rendering support
- Refactored SmartRender function with float type casting and Render function forward declaration
- Changed Render function parameter passing from direct array to pointer array

### Fixed
- Fixed sign logic in forward and backward shift buffer extension calculation
- Fixed black fringing artifacts during anti-aliasing of pixels with transparency by implementing alpha-weighted bilinear sampling
- Fixed row-based optimization optimization for rows entirely before or after the line, now always processes pixel-by-pixel for consistency

### Removed
- Removed FrameSetup function (consolidated into other callbacks)

### Refactor
- Replaced AE sampling suite usage with custom bilinear sampling function
- Changed `sample_params` type from `PF_SampleParams` to `PF_SampPB`

## [1.1.0] - 2025-12-27

### Added
- Initial Smart Render implementation for After Effects
- AE sampling suite integration with sub-pixel sampling
- Custom bilinear sampling function

### Changed
- Replaced custom bilinear sampling with AE's sub-pixel sampling

## [1.0.0] - Initial Release

### Added
- Anchor Point parameter for stretch reference point
- Angle parameter for stretch direction
- Shift Amount parameter (0-10000) for stretch intensity
- Direction parameter (Both/Forward/Backward) for stretch direction
- Basic pixel shifting functionality
