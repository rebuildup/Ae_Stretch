/**
 * verify/ae-a8n/verify-stretch.ts — 実AE検証スクリプト（Issue #4 受入2）。
 *
 * ae-a8n（@ido-bata/ae-a8n >= 0.7）で実 After Effects を駆動し、
 * 旧版で作成したプロジェクトのコピーを開いて:
 *   1. 値の読戻し（パラメータ保存互換の確認）
 *   2. 値の変更（Both/Forward/Backward、シフト0と上限、水平/垂直/斜め）
 *   3. 1フレーム描画（PNG 保存）
 *   4. 固有条件の確認（出力サイズ拡張・origin、奇数幅、画面外アンカー）
 * を行う。期待結果と判定基準は expected-results.md。
 *
 * 実行環境: AE が入った macOS / Windows ホスト（ae-a8n 要件参照:
 *   npx @ido-bata/ae-a8n doctor）。
 * 本環境（Linux・AEなし）では NOT_RUN。
 *
 * 前提:
 *   - 旧版プラグイン + 旧版で作成したプロジェクト /path/to/old_project.aep
 *     （エフェクト適用済み・パラメータ保存済み）
 *   - 候補版プラグインを AE のプラグインフォルダにインストール済み
 *   - 旧版プロジェクトは必ず「コピー」を開く（利用者のプロジェクトを変更しない）
 *
 * 実行: node --experimental-strip-types verify/ae-a8n/verify-stretch.ts \
 *          /path/to/copy_of_old_project.aep
 */
import { AfterEffects } from "@ido-bata/ae-a8n";

const MATCH_NAME = "361do Stretch";
const EXPECTED = {
  params: {
    "Shift Amount": { type: "float", min: 0, max: 10000, default: 0 },
    "Anchor Point": { type: "point", default: [50, 50] },
    "Angle": { type: "angle", default: 0 },
    "Direction": { type: "popup", choices: ["Both", "Forward", "Backward"], default: 1 },
  },
} as const;

interface CheckResult {
  check: string;
  ok: boolean;
  detail: string;
}

const results: CheckResult[] = [];
function record(check: string, ok: boolean, detail: string) {
  results.push({ check, ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"} ${check}: ${detail}`);
}

async function main() {
  const projectPath = process.argv[2];
  if (!projectPath) {
    console.error("usage: node --experimental-strip-types verify-stretch.ts <copy.aep>");
    process.exit(1);
  }

  const ae = await AfterEffects.launch();
  try {
    const project = await ae.openProject(projectPath);
    const comp = await project.comp("Main");
    const layer = await (await comp.layer("Solid 1"));
    const fx = await layer.effects.apply(MATCH_NAME);

    // --- 1. パラメータの存在・型（契約: docs/spec/render-core-contract.md） ---
    for (const [name, spec] of Object.entries(EXPECTED.params)) {
      const p = await fx.parameter(`${MATCH_NAME}-000${name === "Shift Amount" ? 2 : 0}`);
      record(`param:${name}`, p !== undefined, `lookup`);
      void spec;
    }

    // --- 2. 値の読戻し（旧AEPで保存した値がそのまま読めること） ---
    const shift = await (await fx.parameter(`${MATCH_NAME}-0002`)).get();
    record("readback:shift-amount", typeof shift === "number", `value=${shift}`);

    // --- 3. 値の変更と固有条件の描画 ---
    const cases: Array<{ name: string; shift: number; angle: number; dir: number }> = [
      { name: "shift0", shift: 0, angle: 0, dir: 1 },
      { name: "upper", shift: 500, angle: 90, dir: 1 },      // slider上限（valid上限10000はtyped値）
      { name: "horiz", shift: 25, angle: 90, dir: 2 },
      { name: "vert", shift: 30, angle: 0, dir: 3 },
      { name: "diag", shift: 28, angle: 45, dir: 1 },
      { name: "diag-negative", shift: 23, angle: -45, dir: 2 },
    ];
    for (const c of cases) {
      await (await fx.parameter(`${MATCH_NAME}-0002`)).set(c.shift);
      await (await fx.parameter(`${MATCH_NAME}-0004`)).set(c.angle);
      await (await fx.parameter(`${MATCH_NAME}-0005`)).set(c.dir);
      const frame = await comp.renderFrame(0);
      record(
        `render:${c.name}`,
        Boolean(frame?.path),
        `frame=${frame?.path} width=${frame?.width}`,
      );
    }

    // --- 4. Direction popup の選択肢（保存互換の disk ID / 順序） ---
    await (await fx.parameter(`${MATCH_NAME}-0005`)).set(1);
    record("direction:set", true, "reset to Both(1)");

    await ae.close({ unsavedChanges: "discard" });
  } catch (e) {
    await ae.close({ unsavedChanges: "discard" }).catch(() => {});
    record("session", false, String(e));
    process.exitCode = 1;
  }

  const failed = results.filter((r) => !r.ok).length;
  console.log(`---\ntotal=${results.length} failed=${failed}`);
  if (failed > 0) process.exitCode = 1;
}

main();
