//! Old-vs-new comparison driver for the `361do Stretch` effect through aexlo
//! (SUPERVISION.md §5.5, Issue #4 acceptance 2).
//!
//! One plugin binary per process (`render` mode), then a separate `compare`
//! pass diffs the dumps. Failure classification (load / suite / timeout /
//! mismatch) is encoded in the exit code and the meta JSON.
//!
//! ```text
//! compare render  <plugin.aex|.plugin> <out-dir> [--timeout-secs 120]
//! compare compare <old-dir> <new-dir>
//! ```
//!
//! Exit codes (see verify/aexlo/expected-results.md):
//!   0 ok / 1 usage / 2 load-failed / 3 suite-unimplemented
//!   4 timeout / 5 mismatch / 6 compare-input-error
//!
//! Run environment: Windows x64 (`.aex`) or macOS arm64 (`.plugin`).
//! Requires plugin binaries built from the old SHA and the candidate SHA
//! (`docs/build-rust-core.md`), placed outside this repository.

use std::path::{Path, PathBuf};
use std::time::Duration;

use aexlo::{Depth16, Depth32, Depth8, Host, Layer, ParamValue, Pixel, PixelDepth, Time};

// Deterministic cases (mirror of the golden case intents; the input pattern is
// generated here so both processes see identical bytes).
struct Case {
    name: &'static str,
    width: u32,
    height: u32,
    shift: f64,
    angle: f32,
    direction: i32,
    anchor: (i32, i32),
    depth: Depth,
}

#[derive(Clone, Copy, PartialEq)]
enum Depth {
    D8,
    D16,
    D32,
}

impl Depth {
    fn name(self) -> &'static str {
        match self {
            Depth::D8 => "8",
            Depth::D16 => "16",
            Depth::D32 => "32",
        }
    }
}

fn cases() -> Vec<Case> {
    let all = [
        ("shift0_identity", 32, 24, 0.0, 0.0, 1, (11, 8)),
        ("tiny_shift", 32, 24, 0.005, 30.0, 1, (16, 12)),
        ("horiz_both", 40, 28, 25.0, 90.0, 1, (13, 9)),
        ("horiz_forward", 40, 28, 25.0, 90.0, 2, (13, 9)),
        ("horiz_backward", 40, 28, 25.0, 90.0, 3, (27, 19)),
        ("vert_both", 32, 40, 30.0, 0.0, 1, (16, 20)),
        ("diag_both", 36, 26, 28.0, 45.0, 1, (18, 13)),
        ("diag_forward", 33, 25, 33.0, 37.0, 2, (17, 12)),
        ("diag_backward", 33, 25, 19.0, 143.0, 3, (17, 12)),
        ("anchor_offscreen_neg", 28, 20, 15.0, 63.0, 1, (-40, -25)),
        ("anchor_offscreen_pos", 28, 20, 15.0, 63.0, 2, (200, 150)),
        ("upper_limit_slider", 16, 12, 500.0, 90.0, 1, (8, 6)),
        ("boundary_last_rowcol", 34, 22, 17.0, 90.0, 1, (33, 21)),
        ("negative_angle", 30, 22, 23.0, -45.0, 2, (15, 11)),
    ];
    let mut out = Vec::new();
    for depth in [Depth::D8, Depth::D16, Depth::D32] {
        for (name, w, h, shift, angle, dir, anchor) in all {
            out.push(Case {
                name,
                width: w,
                height: h,
                shift,
                angle,
                direction: dir,
                anchor,
                depth,
            });
        }
    }
    out
}

// Failure classification for the meta JSON / exit code.
fn classify_error(err: &aexlo::AexloError) -> &'static str {
    let msg = err.to_string();
    if msg.contains("suite") || msg.contains("Suite") {
        "suite-unimplemented"
    } else if msg.contains("not found") || msg.contains("load") {
        "load-failed"
    } else {
        "render-error"
    }
}

fn pattern_u8(x: u32, y: u32, _w: u32, _h: u32) -> (u8, u8, u8, u8) {
    let v = ((x * 7 + y * 13) % 251) as u8;
    let a = if x.is_multiple_of(5) { 0u8 } else { 160 };
    (a, v, 255 - v, v / 2)
}

// One plugin binary, one process: renders every case and dumps raw output.
fn render_mode(plugin: &Path, out_dir: &Path, timeout_secs: u64) -> i32 {
    // Watchdog: force-exit with the timeout code if a render wedges.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(timeout_secs));
        eprintln!("timeout: watchdog fired after {timeout_secs}s");
        std::process::exit(4);
    });

    std::fs::create_dir_all(out_dir).expect("create out dir");
    let mut fx = match Host::get().load(plugin) {
        Ok(fx) => fx,
        Err(e) => {
            eprintln!("load-failed: {e}");
            return 2;
        }
    };
    fx.set_time(Time::frame(0, 30));

    let mut rendered = 0usize;
    let mut failures: Vec<(String, String)> = Vec::new();
    for case in cases() {
        let result = render_case(&mut fx, &case);
        match result {
            Ok(bytes) => {
                let path = out_dir.join(format!("{}_{}.raw", case.name, case.depth.name()));
                std::fs::write(&path, &bytes).expect("write raw dump");
                write_meta(out_dir, &case, bytes.len() as u64);
                rendered += 1;
            }
            Err(e) => {
                let class = classify_error(&e);
                eprintln!("{} {}: {class}: {e}", case.name, case.depth.name());
                failures.push((
                    format!("{}_{}", case.name, case.depth.name()),
                    class.to_string(),
                ));
                write_failure_meta(out_dir, &case, class);
            }
        }
    }
    let summary = serde_json_summary(out_dir, plugin, rendered, &failures);
    std::fs::write(out_dir.join("summary.json"), summary).expect("write summary");
    println!("rendered {rendered} cases into {}", out_dir.display());
    if failures.is_empty() {
        0
    } else if failures.iter().any(|(_, c)| c == "suite-unimplemented") {
        3
    } else {
        2
    }
}

fn write_meta(out_dir: &Path, case: &Case, len: u64) {
    let path = out_dir.join(format!("{}_{}.json", case.name, case.depth.name()));
    let meta = format!(
        "{{\"case\":\"{}\",\"depth\":\"{}\",\"width\":{},\"height\":{},\"shift\":{},\"angle_deg\":{},\"direction\":{},\"anchor\":[{},{}],\"bytes\":{},\"status\":\"ok\"}}\n",
        case.name, case.depth.name(), case.width, case.height, case.shift, case.angle,
        case.direction, case.anchor.0, case.anchor.1, len
    );
    std::fs::write(path, meta).expect("write meta");
}

fn write_failure_meta(out_dir: &Path, case: &Case, class: &str) {
    let path = out_dir.join(format!("{}_{}.json", case.name, case.depth.name()));
    let meta = format!(
        "{{\"case\":\"{}\",\"depth\":\"{}\",\"status\":\"{}\"}}\n",
        case.name,
        case.depth.name(),
        class
    );
    std::fs::write(path, meta).expect("write meta");
}

fn serde_json_summary(
    out_dir: &Path,
    plugin: &Path,
    rendered: usize,
    failures: &[(String, String)],
) -> String {
    let _ = out_dir;
    let plugin = plugin.display();
    let fails: Vec<String> = failures
        .iter()
        .map(|(c, cl)| format!("{{\"case\":\"{c}\",\"class\":\"{cl}\"}}"))
        .collect();
    format!(
        "{{\"plugin\":\"{plugin}\",\"rendered\":{rendered},\"failures\":[{}]}}\n",
        fails.join(",")
    )
}

fn set_params(fx: &mut aexlo::PluginInstance, case: &Case) -> aexlo::Result<()> {
    // Params (contract, crates/render-core/tests/fixtures/contract.json):
    // 0 input layer, 1 Shift Amount (float), 2 Anchor Point, 3 Angle, 4 Direction.
    fx.set_param(1, ParamValue::Float(case.shift))?;
    fx.set_param(
        2,
        ParamValue::Point {
            x: case.anchor.0 as f32,
            y: case.anchor.1 as f32,
        },
    )?;
    fx.set_param(3, ParamValue::Angle(case.angle))?;
    fx.set_param(4, ParamValue::Popup(case.direction))?;
    Ok(())
}

fn render_case(fx: &mut aexlo::PluginInstance, case: &Case) -> aexlo::Result<Vec<u8>> {
    set_params(fx, case)?;
    match case.depth {
        Depth::D8 => {
            let input = make_layer::<Depth8>(case);
            fx.set_input_layer(input);
            fx.render_frame()?;
            let out = fx.read_output::<Depth8>()?;
            Ok(layer_bytes(&out))
        }
        Depth::D16 => {
            let input = make_layer::<Depth16>(case);
            fx.set_input_layer(input);
            fx.render_frame()?;
            let out = fx.read_output::<Depth16>()?;
            Ok(layer_bytes(&out))
        }
        Depth::D32 => {
            let input = make_layer::<Depth32>(case);
            fx.set_input_layer(input);
            fx.render_frame()?;
            let out = fx.read_output::<Depth32>()?;
            Ok(layer_bytes(&out))
        }
    }
}

fn make_layer<D: PixelDepth>(case: &Case) -> Layer<D> {
    // Both plugin processes build the identical input from the same closure.
    Layer::from_fn(case.width, case.height, |x, y| {
        let (a, r, g, b) = pattern_u8(x, y, case.width, case.height);
        // Pixel::from_unit takes [red, green, blue, alpha] in unit scale;
        // aexlo stores it in the AE-native channel order.
        Pixel::<D>::from_unit([
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            f32::from(a) / 255.0,
        ])
    })
}

/// Dump every pixel as unit-scale RGBA f32 (16 bytes per pixel, LE).
/// This representation is lossless for 8/16/32bpp and depth-independent,
/// so dumps from different depth runs are only compared within the same depth.
fn layer_bytes<D: PixelDepth>(layer: &Layer<D>) -> Vec<u8> {
    let mut out = Vec::with_capacity(layer.len() * 16);
    for px in layer.pixels() {
        for v in px.to_unit() {
            out.extend_from_slice(&v.to_ne_bytes());
        }
    }
    out
}

// Diff pass over two dump directories.
fn compare_mode(old_dir: &Path, new_dir: &Path) -> i32 {
    let mut checked = 0usize;
    let mut mismatches: Vec<String> = Vec::new();
    let mut old_failures = Vec::new();
    let mut new_failures = Vec::new();
    for case in cases() {
        let stem = format!("{}_{}", case.name, case.depth.name());
        let old_raw = old_dir.join(format!("{stem}.raw"));
        let new_raw = new_dir.join(format!("{stem}.raw"));
        match (std::fs::read(&old_raw), std::fs::read(&new_raw)) {
            (Ok(a), Ok(b)) => {
                checked += 1;
                if a != b {
                    let (first, count) = first_diff(&a, &b);
                    mismatches.push(format!(
                        "{stem}: {count} differing bytes (first at {first})"
                    ));
                }
            }
            (Err(_), Err(_)) => {
                // Both sides failed the same case: classification decides.
                let c = meta_class(old_dir, &stem);
                let c2 = meta_class(new_dir, &stem);
                if c == "suite-unimplemented" || c2 == "suite-unimplemented" {
                    old_failures.push(format!("{stem}: suite-unimplemented"));
                } else {
                    old_failures.push(format!("{stem}: old class {c}, new class {c2}"));
                }
            }
            (Err(_), Ok(_)) => new_failures.push(format!(
                "{stem}: old failed ({})",
                meta_class(old_dir, &stem)
            )),
            (Ok(_), Err(_)) => new_failures.push(format!(
                "{stem}: new failed ({})",
                meta_class(new_dir, &stem)
            )),
        }
    }
    println!("compared {checked} case dumps");
    for m in &mismatches {
        println!("MISMATCH {m}");
    }
    for f in old_failures.iter().chain(new_failures.iter()) {
        println!("FAILURE {f}");
    }
    if mismatches.is_empty() && old_failures.is_empty() && new_failures.is_empty() {
        0
    } else if old_failures
        .iter()
        .any(|f| f.contains("suite-unimplemented"))
        || new_failures
            .iter()
            .any(|f| f.contains("suite-unimplemented"))
    {
        3
    } else {
        5
    }
}

fn meta_class(dir: &Path, stem: &str) -> String {
    let meta = std::fs::read_to_string(dir.join(format!("{stem}.json"))).unwrap_or_default();
    for c in [
        "load-failed",
        "suite-unimplemented",
        "timeout",
        "render-error",
    ] {
        if meta.contains(c) {
            return c.to_string();
        }
    }
    "missing".to_string()
}

fn first_diff(a: &[u8], b: &[u8]) -> (usize, usize) {
    let first = a
        .iter()
        .zip(b.iter())
        .position(|(x, y)| x != y)
        .unwrap_or(a.len());
    let count = a.iter().zip(b.iter()).filter(|(x, y)| x != y).count();
    (first, count)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let usage =
        "usage: compare render <plugin> <out-dir> [--timeout-secs N] | compare <old-dir> <new-dir>";
    if args.len() < 2 {
        eprintln!("{usage}");
        std::process::exit(1);
    }
    let code = match args[1].as_str() {
        "render" if args.len() >= 4 => {
            let mut timeout = 300u64;
            if let Some(i) = args.iter().position(|a| a == "--timeout-secs") {
                timeout = args
                    .get(i + 1)
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(timeout);
            }
            render_mode(&PathBuf::from(&args[2]), &PathBuf::from(&args[3]), timeout)
        }
        "compare" if args.len() >= 4 => {
            compare_mode(&PathBuf::from(&args[2]), &PathBuf::from(&args[3]))
        }
        _ => {
            eprintln!("{usage}");
            1
        }
    };
    std::process::exit(code);
}
