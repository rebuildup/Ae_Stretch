//! Criterion bench: Rust core vs the legacy kernel through FFI
//! (cc-built ref harness at -O2, SUPERVISION.md §5.4).
//!
//! Loads (pre-specified in docs/adr/0005-optimization-targets.md):
//! - heavy (main): diagonal cut (angle 45), direction Both, shift 60,
//!   anchor centered — most pixels take the general per-pixel branch with
//!   two alpha-weighted bilinear samples per pixel.
//! - light: horizontal cut (angle 90), direction Forward, shift 30, anchor
//!   far right of the buffer — every row takes the whole-row FastRowSampler
//!   fast path.

use criterion::{criterion_group, criterion_main, Criterion, Throughput};
use std::path::Path;

fn build_ref_harness() {
    use std::sync::OnceLock;
    static BUILT: OnceLock<()> = OnceLock::new();
    BUILT.get_or_init(|| {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ref");
        cc::Build::new()
            .cpp(true)
            .opt_level(2)
            .std("c++17")
            .warnings(false)
            .include(root.join("ae_stub"))
            .file(root.join("reflib.cpp"))
            .flag_if_supported("-pthread")
            .cpp_link_stdlib("stdc++")
            .compile("stretch_ref");
    });
}

#[allow(dead_code)]
extern "C" {
    fn stretch_ref_render(
        depth: i32,
        width: i32,
        height: i32,
        input_width: i32,
        input_height: i32,
        in_data: *const u8,
        in_rowbytes: i64,
        out_data: *mut u8,
        out_rowbytes: i64,
        shift_amount: f32,
        angle_deg: f32,
        direction: i32,
        anchor_x: i32,
        anchor_y: i32,
        origin_x: f32,
        origin_y: f32,
    ) -> i32;
}

#[derive(Clone, Copy)]
struct Load {
    name: &'static str,
    shift: f32,
    angle: f32,
    direction: i32,
    anchor_x: i32,
    anchor_y: i32,
    origin_x: f32,
    origin_y: f32,
    expand: i32,
}

const HEAVY: Load = Load {
    name: "heavy",
    shift: 60.0,
    angle: 45.0,
    direction: 1,
    anchor_x: -1, // replaced with width/2 per size
    anchor_y: -1,
    origin_x: 22.0,
    origin_y: 22.0,
    expand: 44, // ceil(30 * sin(45deg)) on each side, Both halves 60 -> 30
};

const LIGHT: Load = Load {
    name: "light",
    shift: 30.0,
    angle: 90.0,
    direction: 2,
    anchor_x: 2000, // far right: every row takes the whole-row fast path
    anchor_y: -1,
    origin_x: 30.0,
    origin_y: 0.0,
    expand: 30, // left only
};

fn pixel_bytes(depth: i32) -> usize {
    match depth {
        8 => 4,
        16 => 8,
        _ => 16,
    }
}

/// Deterministic bench input (gradients + blocks + alpha variation).
fn make_input(width: usize, height: usize, depth: i32) -> Vec<u8> {
    let px = pixel_bytes(depth);
    let mut buf = vec![0u8; width * height * px];
    for y in 0..height {
        for x in 0..width {
            let v = ((x * 7 + y * 13) % 251) as f32 / 251.0;
            let a = if (x / 16) % 2 == 0 { 1.0f32 } else { 0.75 };
            let (a, r, g, b) = (a, v, 1.0 - v, (v * 0.5 + 0.25));
            let off = (y * width + x) * px;
            match depth {
                8 => {
                    buf[off] = (a * 255.0) as u8;
                    buf[off + 1] = (r * 255.0) as u8;
                    buf[off + 2] = (g * 255.0) as u8;
                    buf[off + 3] = (b * 255.0) as u8;
                }
                16 => {
                    for (i, val) in [a, r, g, b].iter().enumerate() {
                        let q = (*val * 32768.0) as u16;
                        buf[off + 2 * i..off + 2 * i + 2].copy_from_slice(&q.to_ne_bytes());
                    }
                }
                _ => {
                    for (i, val) in [a, r, g, b].iter().enumerate() {
                        buf[off + 4 * i..off + 4 * i + 4].copy_from_slice(&val.to_ne_bytes());
                    }
                }
            }
        }
    }
    buf
}

fn bench_case(c: &mut Criterion, load: Load, width: usize, height: usize, depth: i32) {
    build_ref_harness();

    let px = pixel_bytes(depth);
    let out_w = width + load.expand as usize;
    let out_h = height
        + if load.name == "heavy" {
            load.expand as usize
        } else {
            0
        };
    let anchor_x = if load.anchor_x >= 0 {
        load.anchor_x
    } else {
        (width / 2) as i32
    };
    let anchor_y = if load.anchor_y >= 0 {
        load.anchor_y
    } else {
        (height / 2) as i32
    };

    let input = make_input(width, height, depth);
    let mut out_ref = vec![0u8; out_w * out_h * px];
    let mut out_rust = vec![0u8; out_w * out_h * px];

    let params = render_core::RenderParams {
        shift_amount: load.shift,
        angle_deg: load.angle,
        direction: render_core::Direction::from_popup_value(load.direction),
        anchor_x: anchor_x as f32,
        anchor_y: anchor_y as f32,
        output_origin_x: load.origin_x,
        output_origin_y: load.origin_y,
        width: out_w as i32,
        height: out_h as i32,
        input_width: width as i32,
        input_height: height as i32,
    };
    let depth_e = match depth {
        8 => render_core::Depth::Bits8,
        16 => render_core::Depth::Bits16,
        _ => render_core::Depth::Bits32,
    };

    let group_name = format!("{}_{}p_d{}", load.name, height, depth);
    let mut group = c.benchmark_group(&group_name);
    group
        .sample_size(20)
        .warm_up_time(std::time::Duration::from_secs(1))
        .measurement_time(std::time::Duration::from_secs(4))
        .throughput(Throughput::Bytes((out_w * out_h * px) as u64));

    group.bench_function("ref_ffi", |b| {
        b.iter(|| unsafe {
            let r = stretch_ref_render(
                depth,
                out_w as i32,
                out_h as i32,
                width as i32,
                height as i32,
                input.as_ptr(),
                (width * px) as i64,
                out_ref.as_mut_ptr(),
                (out_w * px) as i64,
                load.shift,
                load.angle,
                load.direction,
                anchor_x,
                anchor_y,
                load.origin_x,
                load.origin_y,
            );
            assert_eq!(r, 0);
            std::hint::black_box(&out_ref);
        })
    });

    group.bench_function("rust_core", |b| {
        b.iter(|| {
            render_core::render(
                &params,
                depth_e,
                &input,
                width * px,
                &mut out_rust,
                out_w * px,
            )
            .unwrap();
            std::hint::black_box(&out_rust);
        })
    });

    // Sanity: both implementations must agree on this bench input
    // (integer depths byte-exact, float within the predefined tolerance).
    if depth == 32 {
        let mut max_err = 0.0f32;
        for (a, b) in out_ref
            .as_chunks::<4>()
            .0
            .iter()
            .zip(out_rust.as_chunks::<4>().0)
        {
            let af = f32::from_ne_bytes([a[0], a[1], a[2], a[3]]);
            let bf = f32::from_ne_bytes([b[0], b[1], b[2], b[3]]);
            max_err = max_err.max((af - bf).abs());
        }
        assert!(
            max_err <= 1.0e-6,
            "bench outputs diverge: max_err {max_err}"
        );
    } else {
        assert_eq!(out_ref, out_rust, "bench outputs must be byte-identical");
    }
    group.finish();
}

fn bench(c: &mut Criterion) {
    // Main load (ADR-0005): 8/16/32bpp, 1080p and 4K.
    bench_case(c, HEAVY, 1920, 1080, 8);
    bench_case(c, HEAVY, 1920, 1080, 16);
    bench_case(c, HEAVY, 1920, 1080, 32);
    bench_case(c, HEAVY, 3840, 2160, 8);
    bench_case(c, HEAVY, 3840, 2160, 16);
    bench_case(c, HEAVY, 3840, 2160, 32);
    // Light load (fast-path rows): 1080p and 4K, 8bpp.
    bench_case(c, LIGHT, 1920, 1080, 8);
    bench_case(c, LIGHT, 3840, 2160, 8);
}

criterion_group! {
    name = benches;
    config = Criterion::default();
    targets = bench
}
criterion_main! {
    benches
}
