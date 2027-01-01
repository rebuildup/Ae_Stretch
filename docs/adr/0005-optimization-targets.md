# ADR-0005: 性能目標と主要負荷の計測

- 日付: 2027-01-01
- 状態: **改善否定的** — 主要負荷で回帰を測定（CI bench job 確定測定）。
  最適化の追跡は別Issueとする（裁定 2027-01-01: 等価移行優先・性能是正は別Issue）。
- 関連: `verify/bench/results-2027-01-01.json`（ローカル）,
  `verify/bench/results-2027-01-01-ci.json`（CI確定測定）,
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
全データ: `verify/bench/results-2027-01-01-ci.json`）。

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
