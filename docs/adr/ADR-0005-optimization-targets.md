# ADR-0005: 性能目標と主要負荷の計測

- 日付: 2027-01-01
- 状態: **改善否定的** — 主要負荷で回帰を測定（CI bench job 確定測定）。
  最適化の追跡は別Issueとする（裁定 2027-01-01: 等価移行優先・性能是正は別Issue）。
- 関連: `verify/bench/results_2027_01_01.json`（ローカル）,
  `verify/bench/results_2027_01_01-ci.json`（CI確定測定）,
  `.github/workflows/core.yml` bench job（workflow_dispatch gate付き）,
  SUPERVISION.md §5.4, Issue #4 受入3

## 主要負荷（事前指定）

Issue #4 固有仕様（「行ごとの不変項と方向分岐」）から選定:

- **heavy（主要負荷）**: 角度45°・方向Both・シフト60・アンカー中心。
  大部分の画素が全般分岐（general case）に入り、画素あたり2回の
  α重み付きバイリニアサンプル + blend が走る。深度8/16/32 × 1080p/4K。
- **light**: 角度90°・方向Forward・シフト30・アンカーを画面右外に配置。
  全行が FastRowSampler の高速経路（行不変項のみ）になる。深度8 × 1080p/4K。

両実装とも `min(16, hardware_concurrency)` スレッドで同一の行分割を行うため、
比較は同一入力・同一プロセス・同一スレッド構成で行われる。

## 目標

- 主要負荷（heavy）で**中央値 10% 以上の短縮**（SUPERVISION §5.4 の基準）。
- 達成できない場合は「改善未証明」と正直に記録し、最適化完了を主張しない。

## 実測（2027-01-01、開発sandbox）

環境: 共有 2-vCPU（Xeon E2288G）、Rust 1.101.0、g++ 14.2（-O2 -ffp-contract=off）、
criterion 0.5（sample_size=20 / warmup 1s / measurement 4s）、3連続実行の各中央値。

**結論: 改善未証明（IMPROVEMENT_NOT_PROVEN）**。

- 同一ベンチマークのラン間中央値が最大 **4倍** 変動した（マルチテナントのCPU争用）。
  例: `heavy_1080p_d8/ref_ffi` の中央値 62.9 / 74.1 / 31.3 ms。
- best-of-3 の比較でも条件ごとに優劣が逆転し、±10% の判定に必要な
  分解能が開発機にはない。Rust core が一貫して旧実装より速いとは言えず、
  遅いとも言えない（データは results JSON に全件保存）。
- 悪化是正として、カーネルのホットパス（画素読み書きの staging 化による
  境界チェック削減、アルゴリズム不変・golden byte-exact 維持）を1回実施済み。

## 最終条件（横断裁定 2027-01-01、更新 2027-01-01）

主要負荷の改善証明は **`.github/workflows/core.yml` の `bench` job**
（`if: github.event_name == 'workflow_dispatch'` gate付き、push/PRではskip）
での再計測を最終条件とする。横断裁定の実証により `verify.yml` は default branch
未登録のため merge 前 dispatch 不可（bench job は core.yml に置く運用）。
手順: core.yml を `ref=<branch>` で dispatch → `bench_run_*.log`（3連続実行）と
`peak_memory.log`（`/usr/bin/time -v` の Maximum resident set size・wall clock）
を確認 → 中央値比較を `verify/bench/results-<date>.json` に追記し本 ADR を更新する。
判定が 10% 未満なら「改善未証明」のまま記録する（最適化完了とはしない）。

## 静穐環境実測結果（CI bench job、2027-01-01 実施・確定）

run: https://github.com/rebuildup/Ae_Stretch/actions/runs/53126903172
（`ref=4`、commit `a63ea5b`、ubuntu-latest、criterion 3連続実行、
全データ: `verify/bench/results_2027_01_01-ci.json`）。

**判定: 改善否定的（NEGATIVE）。主要負荷全条件で回帰を測定（REGRESSION_MEASURED）。
受入目標（主要負荷で中央値 ≥10% 改善）は
不達成であり、最適化完了とは主張しない。**

主要負荷（heavy）の中央値比較:

| 条件 | 旧実装 (ref_ffi) | Rust core | 差 |
| --- | --- | --- | --- |
| 1080p d8 | 17.985 ms | 24.782 ms | **+37.8%** |
| 1080p d16 | 18.378 ms | 24.968 ms | **+35.9%** |
| 1080p d32 | 11.167 ms | 19.194 ms | **+71.9%** |
| 4K d8 | 69.167 ms | 95.585 ms | **+38.2%** |
| 4K d16 | 71.365 ms | 96.466 ms | **+35.2%** |
| 4K d32 | 43.301 ms | 74.223 ms | **+71.4%** |

軽負荷（fast path）: 1080p **+151.0%**、4K **+122.3%**。

- run間ばらつきは全条件 <2%（開発sandboxの2〜4倍変動と対照的）で、
  **高信頼の負結果**である。以後の改善判定もこの job で再計測する。
- ピークメモリ（プロセス粒度・新旧同一プロセス内実行のため分離計測ではない）:
  Maximum resident set size = 約 452〜458 MB（3 run）。wall clock 2:13〜2:27。
- 所見: 本PRの優先順位は SUPERVISION §5 どおりビット互換が最優先で、カーネルは
  旧実装の演算順を逐次再現している（境界検査・slice indexチェック・行分割の
  staging を含む）。劣化の是正は本Issueのスコープ外とし、後続の最適化作業
  （golden byte-exact を維持したまま）で本 job を以て判定する。

## 補足

- 全体（実バイナル旧vs新）の性能測定は SDK token 復旧後の aexlo/CI で実施
  （本環境では NOT_RUN）。
- ピークメモリ: Rust core は行スライス参照のみで追加確保なし
  （旧実装の `std::vector<std::thread>` に相当する Vec 1本を除く）。
  実測は CI bench job（core.yml `bench`）で `/usr/bin/time -v` を併記し
  `peak_memory.log` として記録する。**粒度は bench プロセス全体**であり、
  criterion が新旧両実装を同一プロセス内で実行するため実装別の分離計測では
  ない点に注意（静穐環境での相対比較・回帰検知用途）。

## 性能是正ラウンド1〜3（CI bench job・2027-01-01、branch 6 / PR #9）

起点: 上記の回帰確定測定（a63ea5b, ref=4）。監督レビュー verdict FAIL を受け、
branch 6 の perf ループで 3 ラウンド実施（開発機では callgrind/cachegrind による
命令数・命令ミックスの決定論的指標を主指標とし、時間計測は参考値とした
— 開発機はマルチテナントで変動大）。

| ラウンド | commit | CI run | 主要負荷 rust/ref 比（1080p d8/d16/d32・4K d8/d16/d32） | light 1080p / 4K |
| --- | --- | --- | --- | --- |
| 確定測定 | 3695260 | 53173336318 | +24.6 / +22.9 / +17.4 / +25.0 / +20.3 / +17.3% | +48.7 / +16.2% |
| 1 | 892e07f | 53179030790 | +23.5 / +18.1 / +31.5 / +23.8 / +19.9 / +10.7% | +88.9 / +32.2% |
| 2 | 78c144c | 53180425020 | +30.3 / +27.1 / +31.5 / +29.4 / +26.2 / +31.4% | +77.0 / +8.6% |
| 3 | ce162b4 | 53181618446 | **+17.9 / +11.4 / +5.4 / +17.8 / +10.2 / +4.9%** | **+2.5 / −3.0%** |

- 比はラン内（同一runner・同一プロセス）の rust_core/ref_ffi 中央値比
  （criterion invocation 3回の中央値）。run間は runner の異質性が支配的
  （同一 ref コードで heavy 1080p d8 の中央値が 13.8/18.0/23.9 ms と変動）で、
  ラン間比は判定に使わない。全データ: `verify/bench/results_2027_01_01-ci-rounds.json`。
- ラウンド1 (892e07f): libm floorf PLT呼びの排除（inline floor、全入力 bit-exact）・
  画素単位の1load/1store化・幅の int→float 変換のループ外退避。
  heavy d8/d16 と light 4K は改善したが、**heavy d32 と light 1080p は悪化**
  （extract→recompose の依存チェーン追加が light の全行 fast path で顕在化）。
- ラウンド2 (78c144c): legacy_floor を分岐レス化（u32 magnitude guard +
  to_int_unchecked + 分岐レス少数部選択）、RowSampler の direct 行選択を
  setup へ退避（行不変項）。ローカル決定論指標は改善したが CI 比は混食
  （runner 変動を分離できない）。
- ラウンド3 (ce162b4): 全行 shift fast path を生画素 copy に特化
  （copy_pixel: 1 unaligned load + 1 store。fast path は画素を無改変で
  格納するため raw copy が load_at+store_at と byte 等価）。
  **全8条件で base 比改善**。light 1080p は +2.5%（ほぼ同等）、
  light 4K は **−3.0%（Rust が逆転）**。
- **判定: 改善は全条件で証明されたが、受入目標（主要負荷で中央値 ≥10% 短縮、
  すなわち heavy で rust が ref より 10% 速い）は未達**。heavy の残差は
  general case ループの codegen 品質（IPC）に由来し、命令数では既に ref 比
  −1.9% である（ローカル callgrind; light は Ir −20.0% / Dr −88% / Dw −56% /
  Bc −31.5%）。ラウンド3 まで使用（目安上限）。以後の最適化は別ラウンドとして
  監督の裁定を待つ。
- NOT_RUN: 実バイナリ比較（aexlo）は SDK token 更新まで不可、
  実AE検証（ae-a8n）はホスト不在。本測定はプロセス内 FFI 経由の
  カーネル比較であり、PiPL/ホスト層オーバーヘッドは含まない。

## ラウンド4 (45306f9): SSE4.1 4画素ブロック化 + byte-exact性の実証

監督裁定(ラウンド4)を実施: d8 専用の SSE4.1 4画素ブロック経路
(lanes = 画素) を both 方向 general case に接続 (runtime detect + scalar fallback)、
byte-exact を新規の同値試験で証明:

- 試験: sample_x4/blend_x4/general_block vs scalar 経路を乱数座標 600+800+600
  ケースで比較 (範囲外・整数 fast path・-0.0・非有限を含む)。byte-exact 契約維持。
- **試験が3件の実バグを検出・修正** (commit 前に全て解決):
  1. `from_f` の signed pack 連鎖が 128..255 を +127 に飽和
     (−128 バイアス → pack → wrapping +128 → レーンマスクで修正),
  2. `a_acc` だけがマスク済み weight を使わず
     (範囲外コーナーのダミー画素が漏泄。スカラーは分岐内で `a += a00*w00`),
  3. fast path 判定に `fy < EPSILON` が欠落 (整数x・小数y で raw fast path 誤発動)。
- **CI bench (3回 dispatch, 53186535369/53186547647/53186560269, ラン内 paired 比
  の中央値で判定)**: heavy 1080p d8 +10.5% / d16 +27.8% / d32 +30.1% /
  2160p d8 +12.4% / d16 +27.7% / d32 +26.5% / light 1080p +2.1% / light 4K +37.2%。
  **受入 (≤1.05) 未達**。ラウンド4の打ち止め条項により、これ以上の最適化ラウンドは実施しない。
- **測定妥当性の発見**: ラン内 paired 比が byte-identical コードでも runner 状態に
  依存する。light 4K (fast path のみ、ラウンド3からコード不変) は ラウンド3で 0.970 →
  今回 1.31..1.43、heavy d32 (ラウンド4で x4 化せず) は 1.054 → 1.114/1.301/1.333。
  決定論指標の Ir では d32 の残差は +5.47% (head 45306f9, cachegrind, rust/ref =
  10,863,322,719 / 10,300,229,217 = 1.0547) でラウンド3の時間比 1.054 と一致 →
  今回の 1.30 はコード退行ではなく runner ノイズ。**ノイズフロア (±25%以上) が
  証明すべき残差 (5〜15%) より大きく、この runner pool では時間比による ≤1.05
  判定は決定不能**。runner の固定 (self-hosted/pinned) または計数ベースの受入
  指標への切替を監督に提議。
- Ir補助データ (cachegrind, 20 iters, heavy 1920x1080, head 45306f9):
  d8 rust/ref = 11,896,621,320 / 13,937,353,454 = **0.8536 (ref比 −14.6%)**、
  d16 = 14,032,586,990 / 13,989,490,982 = **1.0031 (+0.3%)**、
  d32 = 10,863,322,719 / 10,300,229,217 = **1.0547 (+5.5%)**。
  → d8 は命令数で既に ref を 14.6% 下回り、時間比 +10.5% の残差は
  codegen 品質 (IPC/メモリ) に由来。d16 は命令数ほぼ同等 (+0.3%)。
- NOT_RUN: 実バイナリ比較 (aexlo; SDK token 失効)、実AE検証 (ae-a8n; ホスト不在)。
  本測定はプロセス内 FFI 経由のカーネル比較。

### 監督裁定 (ラウンド4受入): 一次受入指標を決定論的Ir比へ切替

- 根拠: byte-identicalコードでラン内paired時間比が 0.970 → 1.37 と変動し、
  このrunner poolのノイズフロア (±25%超) が証明すべき残差 (5〜15%) を上回る。
  GitHub-hosted runnerはhardware状態をpinできず、複数run集計もノイズフロア
  自体が残差を上回るため統計的に無意味。
- **一次受入指標: cachegrind Ir比 (head vs ref、同一機・同一ツールチェーン・
  20 iters)**。時間比CI benchは引き続き実施・記録するが「測定アーティファクト
  含む参考値・ノイズフロア超過のため決定不能」と明記する。
- 実バイナリ全体の最終確定測定は aexlo 比較 (SDK token更新後、Issue #8系) に
  委ねる = NOT_RUN。
- **Ir比の全条件結果 (head 45306f9)**:
  heavy d8 = 11,896,621,320 / 13,937,353,454 = **0.8536 (−14.6%)** /
  d16 = 14,032,586,990 / 13,989,490,982 = **1.0031 (+0.3%)** /
  d32 = 10,863,322,719 / 10,300,229,217 = **1.0547 (+5.5%)** /
  light 1080p d8 = 1,723,063,968 / 2,352,590,330 = **0.7324 (−26.8%)** /
  light 4K d8 = 16,283,099,308 / 18,199,118,370 = **0.8947 (−10.5%)**。
- **Issue #6の回帰 (heavy +35〜72% / light +122〜151%) はIr基準で解消**
  (d8 −14.6% / d16 +0.3% / d32 +5.5%、light ほぼ同等=大幅改善)。残差
  (d32 +5.5%) と時間比の決定不能性はPR本文に正直に記載済み。
