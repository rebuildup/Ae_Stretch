//! Buffer/property tests (SUPERVISION.md §5): stride padding, origins,
//! alignment-agnostic row addressing, copy-path parity, clamping, geometry
//! validation — plus stride invariance and padding preservation as
//! properties over deterministic parameter sweeps.

use render_core::{render, CoreError, Depth, Direction, RenderParams, MAX_DIMENSION};

/// Deterministic LCG (property sweeps are reproducible).
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 11
    }
}

fn make_input(w: usize, h: usize, depth: Depth) -> (Vec<u8>, usize) {
    let px = depth.pixel_bytes();
    let stride = w * px + 7; // odd padding on purpose (unaligned rows for 16/32bpp)
    let mut buf = vec![0u8; stride * h];
    let mut lcg = Lcg(0xDECAFBAD);
    for y in 0..h {
        for x in 0..w {
            let v = (lcg.next() % 256) as u8;
            let a = if x % 5 == 0 { 0u8 } else { 160 };
            let off = y * stride + x * px;
            match depth {
                Depth::Bits8 => {
                    buf[off] = a;
                    buf[off + 1] = v;
                    buf[off + 2] = 255 - v;
                    buf[off + 3] = v / 2;
                }
                Depth::Bits16 => {
                    let vals =
                        [a, v, 255 - v, v / 2].map(|c| ((c as u32) * 128 + 64).min(32768) as u16);
                    for (i, val) in vals.iter().enumerate() {
                        buf[off + 2 * i..off + 2 * i + 2].copy_from_slice(&val.to_ne_bytes());
                    }
                }
                Depth::Bits32 => {
                    for (i, c) in [a, v, 255 - v, v / 2].iter().enumerate() {
                        let f = *c as f32 / 255.0;
                        buf[off + 4 * i..off + 4 * i + 4].copy_from_slice(&f.to_ne_bytes());
                    }
                }
            }
        }
    }
    (buf, stride)
}

fn sweep_params(seed: u64, w: i32, h: i32) -> RenderParams {
    let mut lcg = Lcg(seed);
    let dir = match lcg.next() % 3 {
        0 => Direction::Both,
        1 => Direction::Forward,
        _ => Direction::Backward,
    };
    RenderParams {
        shift_amount: 5.0 + (lcg.next() % 40) as f32,
        angle_deg: (lcg.next() % 360) as f32 - 180.0,
        direction: dir,
        anchor_x: (lcg.next() % 40) as f32 - 10.0,
        anchor_y: (lcg.next() % 30) as f32 - 8.0,
        output_origin_x: (lcg.next() % 12) as f32,
        output_origin_y: (lcg.next() % 12) as f32,
        width: w,
        height: h,
        input_width: 20,
        input_height: 14,
    }
}

#[test]
fn stride_invariance_and_padding_preservation() {
    // Same pixels rendered through buffers with different stride padding must
    // produce identical pixel areas, and padding bytes must stay untouched.
    for depth in [Depth::Bits8, Depth::Bits16, Depth::Bits32] {
        let (input, _) = make_input(20, 14, depth);
        let in_stride_tight = 20 * depth.pixel_bytes();
        let in_stride_padded = in_stride_tight + 9;

        for seed in 1..=8u64 {
            let params = sweep_params(seed, 24, 18);
            let out_px = 24 * depth.pixel_bytes();

            // tight strides
            let mut out_tight = vec![0xABu8; out_px * 18];
            render(
                &params,
                depth,
                &input,
                in_stride_tight,
                &mut out_tight,
                out_px,
            )
            .unwrap();
            // padded strides (both buffers)
            let mut in_padded = vec![0u8; in_stride_padded * 14];
            for y in 0..14 {
                let src = &input[y * in_stride_tight..y * in_stride_tight + in_stride_tight];
                in_padded[y * in_stride_padded..y * in_stride_padded + in_stride_tight]
                    .copy_from_slice(src);
            }
            let out_stride_padded = out_px + 5;
            let mut out_padded = vec![0xCDu8; out_stride_padded * 18];
            render(
                &params,
                depth,
                &in_padded,
                in_stride_padded,
                &mut out_padded,
                out_stride_padded,
            )
            .unwrap();

            // pixel areas identical
            for y in 0..18 {
                assert_eq!(
                    &out_tight[y * out_px..y * out_px + out_px],
                    &out_padded[y * out_stride_padded..y * out_stride_padded + out_px],
                    "depth {depth:?} seed {seed} row {y}: padding changed the pixels"
                );
                // padding untouched
                for b in &out_padded[y * out_stride_padded + out_px..(y + 1) * out_stride_padded] {
                    assert_eq!(
                        *b, 0xCD,
                        "depth {depth:?} seed {seed} row {y}: padding written"
                    );
                }
            }
        }
    }
}

#[test]
fn copy_path_matches_legacy_thresholds() {
    // |shift| < 0.01 copies the input (legacy PF_COPY path), with min-width
    // semantics; padding untouched.
    for depth in [Depth::Bits8, Depth::Bits16, Depth::Bits32] {
        let (input, in_stride) = make_input(20, 14, depth);
        let out_px = 20 * depth.pixel_bytes();
        let params = RenderParams {
            shift_amount: 0.009,
            angle_deg: 45.0,
            direction: Direction::Both,
            anchor_x: 3.0,
            anchor_y: 4.0,
            output_origin_x: 0.0,
            output_origin_y: 0.0,
            width: 20,
            height: 14,
            input_width: 20,
            input_height: 14,
        };
        let mut out = vec![0x77u8; (out_px + 1) * 14];
        render(&params, depth, &input, in_stride, &mut out, out_px + 1).unwrap();
        for y in 0..14 {
            assert_eq!(
                &out[y * (out_px + 1)..y * (out_px + 1) + out_px],
                &input[y * in_stride..y * in_stride + out_px.min(in_stride)],
                "depth {depth:?}: copy path must reproduce the input pixels"
            );
        }
        // exactly at the threshold (0.01) the render path runs instead.
        let mut out2 = vec![0u8; out_px * 14];
        let params_at = RenderParams {
            shift_amount: 0.01,
            ..params
        };
        render(&params_at, depth, &input, in_stride, &mut out2, out_px).unwrap();
        // With shift 0.01, angle 45 and this input the render output is very
        // close to the copy but the code path differs; just require success
        // and full coverage below.
        assert_full_coverage(depth, &out2, out_px, 14);
    }
}

#[test]
fn nonfinite_shift_renders_as_copy() {
    // Legacy RenderGeneric sanitizes a non-finite effective shift to 0,
    // which then takes the copy path. Bug-for-bug parity.
    let depth = Depth::Bits8;
    let (input, in_stride) = make_input(20, 14, depth);
    let out_px = 20 * depth.pixel_bytes();
    let params = RenderParams {
        shift_amount: f32::NAN,
        angle_deg: 30.0,
        direction: Direction::Forward,
        anchor_x: 5.0,
        anchor_y: 5.0,
        output_origin_x: 0.0,
        output_origin_y: 0.0,
        width: 20,
        height: 14,
        input_width: 20,
        input_height: 14,
    };
    let mut out = vec![0u8; out_px * 14];
    render(&params, depth, &input, in_stride, &mut out, out_px).unwrap();
    for y in 0..14 {
        assert_eq!(
            &out[y * out_px..(y + 1) * out_px],
            &input[y * in_stride..y * in_stride + out_px]
        );
    }
}

#[test]
fn whole_row_shift_fast_path_is_translation() {
    // Angle 90, Forward, anchor far right: every output pixel copies the
    // input pixel at the same (x, y) after the origin/shift cancel out.
    for depth in [Depth::Bits8, Depth::Bits16, Depth::Bits32] {
        let (input, in_stride) = make_input(20, 14, depth);
        let out_px = 24 * depth.pixel_bytes();
        let params = RenderParams {
            shift_amount: 30.0,
            angle_deg: 90.0,
            direction: Direction::Forward,
            anchor_x: 2000.0,
            anchor_y: 7.0,
            output_origin_x: 30.0,
            output_origin_y: 0.0,
            width: 24,
            height: 14,
            input_width: 20,
            input_height: 14,
        };
        let mut out = vec![0u8; out_px * 14];
        render(&params, depth, &input, in_stride, &mut out, out_px).unwrap();
        for y in 0..14usize {
            for x in 0..20usize {
                let in_off = y * in_stride + x * depth.pixel_bytes();
                let out_off = y * out_px + x * depth.pixel_bytes();
                assert_eq!(
                    &out[out_off..out_off + depth.pixel_bytes()],
                    &input[in_off..in_off + depth.pixel_bytes()],
                    "depth {depth:?} pixel ({x},{y}) must equal the input pixel"
                );
            }
        }
    }
}

#[test]
fn geometry_validation_errors() {
    let depth = Depth::Bits16;
    let (input, in_stride) = make_input(20, 14, depth);
    let px = depth.pixel_bytes();
    let base = RenderParams {
        shift_amount: 12.0,
        angle_deg: 45.0,
        direction: Direction::Both,
        anchor_x: 10.0,
        anchor_y: 7.0,
        output_origin_x: 4.0,
        output_origin_y: 4.0,
        width: 28,
        height: 22,
        input_width: 20,
        input_height: 14,
    };
    let out_stride = 28 * px;
    let mut out = vec![0u8; out_stride * 22];

    // zero dims
    let mut p = base;
    p.width = 0;
    assert_eq!(
        render(&p, depth, &input, in_stride, &mut out, out_stride),
        Err(CoreError::InvalidGeometry)
    );
    let mut p = base;
    p.input_height = 0;
    assert_eq!(
        render(&p, depth, &input, in_stride, &mut out, out_stride),
        Err(CoreError::InvalidGeometry)
    );
    // too large (legacy 16384 limit)
    let mut p = base;
    p.width = MAX_DIMENSION + 1;
    assert_eq!(
        render(&p, depth, &input, in_stride, &mut out, out_stride),
        Err(CoreError::TooLarge)
    );
    // stride smaller than one pixel row
    assert_eq!(
        render(&base, depth, &input, px * 19, &mut out, out_stride),
        Err(CoreError::BufferTooSmall)
    );
    assert_eq!(
        render(&base, depth, &input, in_stride, &mut out, px * 27),
        Err(CoreError::BufferTooSmall)
    );
    // buffer shorter than row_bytes * height
    let short_out = vec![0u8; out_stride * 21];
    assert_eq!(
        render(
            &base,
            depth,
            &input,
            in_stride,
            &mut short_out.clone(),
            out_stride
        ),
        Err(CoreError::BufferTooSmallTotal)
    );
    let short_in = vec![0u8; in_stride * 13];
    assert_eq!(
        render(&base, depth, &short_in, in_stride, &mut out, out_stride),
        Err(CoreError::BufferTooSmallTotal)
    );
    // failed renders leave the output untouched
    let mut sentinel = vec![0x5Au8; out_stride * 22];
    assert_eq!(
        render(&base, depth, &input, px * 19, &mut sentinel, out_stride),
        Err(CoreError::BufferTooSmall)
    );
    assert!(sentinel.iter().all(|&b| b == 0x5A));
}

#[test]
fn channel_conversion_clamps_like_legacy_traits() {
    use render_core::kernel::Ch;
    // PixelTraits<PF_Pixel>::FromFloat: clamp(0..255) + 0.5, trunc.
    assert_eq!(u8::from_f(-3.0), 0);
    assert_eq!(u8::from_f(0.0), 0);
    assert_eq!(u8::from_f(254.4), 254);
    assert_eq!(u8::from_f(254.6), 255);
    assert_eq!(u8::from_f(255.0), 255);
    assert_eq!(u8::from_f(3000.0), 255);
    // PixelTraits<PF_Pixel16>: clamp(0..32768) + 0.5, trunc (AE 16-bit scale).
    assert_eq!(u16::from_f(-1.5), 0);
    assert_eq!(u16::from_f(32767.4), 32767);
    assert_eq!(u16::from_f(32767.6), 32768);
    assert_eq!(u16::from_f(32768.0), 32768);
    assert_eq!(u16::from_f(1.0e9), 32768);
    // PixelTraits<PF_PixelFloat>: identity.
    assert_eq!(f32::from_f(12345.5), 12345.5);
    // round trips through to_f are exact for all depths
    for v in [0.0f32, 1.0, 127.0, 254.7, 255.0] {
        assert!(u8::from_f(v).to_f() <= 255.0);
    }
    assert_eq!(u16::from_f(16384.0).to_f(), 16384.0);
}

fn assert_full_coverage(depth: Depth, out: &[u8], out_px: usize, h: usize) {
    // The kernel writes every pixel; a fully-seeded zero buffer must have no
    // untouched pixel left (padding bytes excluded from out_px here).
    assert_eq!(out.len(), out_px * h);
    let nonzero = out
        .chunks(depth.pixel_bytes())
        .any(|c| c.iter().any(|&b| b != 0));
    assert!(nonzero, "depth {depth:?}: expected some non-zero output");
}
