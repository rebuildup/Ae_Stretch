//! Verbatim port of the legacy Stretch render kernel
//! (`ref/legacy/Stretch.cpp` at baseline `41813e7`):
//! `ProcessRowsBoth` / `ProcessRowsForward` / `ProcessRowsBackward`,
//! `SampleBilinear`, `FastRowSampler`, `BlendPixels` and the
//! `PixelTraits` conversions.
//!
//! Every floating-point operation keeps the legacy evaluation order so the
//! integer depths (8/16bpc) match the reference harness byte-for-byte and the
//! float depth matches within the predefined tolerance
//! (`docs/spec/render-core-contract.md`).

use crate::{Direction, RenderParams};
use std::marker::PhantomData;

// Legacy constants (Stretch.h).
pub const ALPHA_THRESHOLD: f32 = 0.001;
pub const FEATHER_AMOUNT: f32 = 0.5;
pub const EPSILON: f32 = 0.001;
pub const WEIGHT_THRESHOLD: f32 = 0.999;

// Legacy copy-path threshold (RenderGeneric).
const COPY_THRESHOLD: f32 = 0.01;
// Legacy thread cap (RenderGeneric).
pub const MAX_THREADS: usize = 16;

/// One color channel of a pixel; mirrors a `PixelTraits<PF_Pixel*>` specialization.
pub trait Ch: Copy + 'static {
    const ZERO: Self;
    const SIZE: usize;
    fn to_f(self) -> f32;
    fn from_f(v: f32) -> Self;
    fn read(p: &[u8]) -> Self;
    fn write(self, p: &mut [u8]);
    /// Whole-pixel load at byte offset `off` (one unaligned load, like the
    /// legacy `row[x0]` struct copy). Precondition: `off + 4 * SIZE <= len`.
    fn read_px(p: &[u8], off: usize) -> Px<Self>;
    /// Whole-pixel store at byte offset `off` (one unaligned store, like the
    /// legacy `out_row[x] = pixel` struct store). Precondition:
    /// `off + 4 * SIZE <= len`.
    fn write_px(row: &mut [u8], off: usize, px: Px<Self>);
}

/// Port of the legacy `ClampScalar` (NaN falls through both comparisons).
/// Port of the legacy `ClampScalar` (NaN falls through both comparisons and
/// returns v). Written as two selects — the same comparisons in the same
/// order, each returning the same value — so the per-channel clamp compiles
/// branchless (maxss/minss or cmovs) like the legacy x86 build's inline
/// sequence, instead of two data-dependent branches per channel (up to 12
/// `from_f` calls per pixel in the heavy general case). Bit-exact for all
/// inputs: NaN -> both selects fall through -> v (NaN); -0.0 -> -0.0.
#[inline]
fn clamp_scalar(value: f32, min_value: f32, max_value: f32) -> f32 {
    let c = if value < min_value { min_value } else { value };
    if c > max_value {
        max_value
    } else {
        c
    }
}

/// Exact inline replacement for libm `floorf` on the per-pixel sampling path.
///
/// The legacy x86 build compiles `floorf` to a branchless inline SSE sequence
/// (no libm call); Rust lowers `f32::floor` to a libm `floorf` call through
/// the PLT, which costs ~15 Ir per pixel and adds one indirect (PLT) branch
/// per call — a per-pixel branch the reference does not execute. A branchy
/// inline replacement would trade the indirect branch for up to four
/// data-dependent conditional branches per call (up to four calls per pixel
/// in the heavy general case), so this version is itself branchless (the
/// range select compiles to a `cmov`) and keeps `floorf`'s exact result:
/// - `|v| >= 2^23` finite values are already integers, so `floorf(v) == v`;
///   `NaN`/`±inf` are selected out by the same `u32` magnitude compare
///   (`abs & 0x7fff_ffff < 2^23` is false for NaN and ±inf) and pass through.
/// - below `2^23` the value fits `i32` exactly, and a negative fractional
///   value subtracts one. The truncation uses `to_int_unchecked` (the plain
///   `cvttss2si` of the legacy code — no saturating-cast fixup): the range
///   guard proves `|v| < 2^23` and non-NaN, so the conversion is exact.
///
/// One deliberate, unobservable exception: `floorf(-0.0) == -0.0` while the
/// trunc path returns `+0.0` for `v == -0.0`. Comparisons treat the two zeros
/// as equal, and every downstream use of the coordinate is a compare, a
/// `+ 1.0`, or a subtraction/product feeding sums accumulated from `+0.0`,
/// so the output bits are identical for all inputs (see the equivalence note
/// on `sample_bilinear`; the golden fixtures confirm byte-exactness).
#[inline]
fn legacy_floor(v: f32) -> f32 {
    if v.to_bits() & 0x7fff_ffff >= 0x4b00_0000 {
        // |v| >= 2^23 (already an integer), ±inf, or NaN: floorf(v) == v.
        return v;
    }
    // SAFETY: |v| < 2^23 and v is not NaN, so the truncation toward zero is
    // exact and in range (the legacy x86 code is a plain `cvttss2si` too).
    let t = unsafe { v.to_int_unchecked::<i32>() } as f32;
    let frac = (t != v) as i32 & (v < 0.0) as i32;
    t - frac as f32
}

impl Ch for u8 {
    const ZERO: u8 = 0;
    const SIZE: usize = 1;
    #[inline]
    fn to_f(self) -> f32 {
        self as f32
    }
    #[inline]
    fn from_f(v: f32) -> u8 {
        // static_cast<A_u_char>(ClampScalar(v, 0, 255) + 0.5f): trunc toward zero.
        (clamp_scalar(v, 0.0, 255.0) + 0.5) as u8
    }
    #[inline]
    fn read(p: &[u8]) -> u8 {
        p[0]
    }
    #[inline]
    fn write(self, p: &mut [u8]) {
        p[0] = self;
    }
    #[inline]
    fn read_px(p: &[u8], off: usize) -> Px<Self> {
        // SAFETY: caller guarantees `off + 4 <= p.len()`; `read_unaligned` on
        // a `u32` reads exactly those 4 bytes (byte-exact: the channel values
        // are the raw bytes, no arithmetic). AE hosts (win x64 / mac arm64)
        // are little-endian, so the LE byte order of `to_le_bytes` matches
        // the buffer's ARGB memory order.
        let w = unsafe { (p.as_ptr().add(off) as *const u32).read_unaligned() };
        let [a, r, g, b] = w.to_le_bytes();
        [a, r, g, b]
    }
    #[inline]
    fn write_px(row: &mut [u8], off: usize, px: Px<Self>) {
        // `from_le_bytes` -> one NE store keeps the ARGB memory order
        // byte-for-byte (channel values are copied, no arithmetic).
        let w = u32::from_le_bytes([px[0], px[1], px[2], px[3]]);
        // SAFETY: caller guarantees `off + 4 <= row.len()`.
        unsafe { (row.as_mut_ptr().add(off) as *mut u32).write_unaligned(w) };
    }
}

impl Ch for u16 {
    const ZERO: u16 = 0;
    const SIZE: usize = 2;
    #[inline]
    fn to_f(self) -> f32 {
        self as f32
    }
    #[inline]
    fn from_f(v: f32) -> u16 {
        (clamp_scalar(v, 0.0, 32768.0) + 0.5) as u16
    }
    #[inline]
    fn read(p: &[u8]) -> u16 {
        u16::from_ne_bytes([p[0], p[1]])
    }
    #[inline]
    fn write(self, p: &mut [u8]) {
        p[..2].copy_from_slice(&self.to_ne_bytes());
    }
    #[inline]
    fn read_px(p: &[u8], off: usize) -> Px<Self> {
        // SAFETY: caller guarantees `off + 8 <= p.len()`; one unaligned `u64`
        // load covers the pixel (byte-exact: `to_le_bytes` on a NE-read value
        // reproduces the memory byte order on both endiannesses, and the
        // channel `u16`s are the raw halves — no arithmetic).
        let q = unsafe { (p.as_ptr().add(off) as *const u64).read_unaligned() };
        let b = q.to_le_bytes();
        [
            u16::from_le_bytes([b[0], b[1]]),
            u16::from_le_bytes([b[2], b[3]]),
            u16::from_le_bytes([b[4], b[5]]),
            u16::from_le_bytes([b[6], b[7]]),
        ]
    }
    #[inline]
    fn write_px(row: &mut [u8], off: usize, px: Px<Self>) {
        // `from_le_bytes` per channel -> one NE store keeps the ARGB memory
        // order byte-for-byte (channel values are copied, no arithmetic).
        let b0 = px[0].to_le_bytes();
        let b1 = px[1].to_le_bytes();
        let b2 = px[2].to_le_bytes();
        let b3 = px[3].to_le_bytes();
        let q = u64::from_le_bytes([b0[0], b0[1], b1[0], b1[1], b2[0], b2[1], b3[0], b3[1]]);
        // SAFETY: caller guarantees `off + 8 <= row.len()`.
        unsafe { (row.as_mut_ptr().add(off) as *mut u64).write_unaligned(q) };
    }
}

impl Ch for f32 {
    const ZERO: f32 = 0.0;
    const SIZE: usize = 4;
    #[inline]
    fn to_f(self) -> f32 {
        self
    }
    #[inline]
    fn from_f(v: f32) -> f32 {
        v
    }
    #[inline]
    fn read(p: &[u8]) -> f32 {
        f32::from_ne_bytes([p[0], p[1], p[2], p[3]])
    }
    #[inline]
    fn write(self, p: &mut [u8]) {
        p[..4].copy_from_slice(&self.to_ne_bytes());
    }
    #[inline]
    fn read_px(p: &[u8], off: usize) -> Px<Self> {
        // SAFETY: caller guarantees `off + 16 <= p.len()`; `from_bits` is a
        // bit-preserving reinterpreation of the raw channel words (no
        // arithmetic — NaN payloads and all bit patterns pass through).
        let q = unsafe { (p.as_ptr().add(off) as *const [u8; 16]).read_unaligned() };
        [
            f32::from_ne_bytes([q[0], q[1], q[2], q[3]]),
            f32::from_ne_bytes([q[4], q[5], q[6], q[7]]),
            f32::from_ne_bytes([q[8], q[9], q[10], q[11]]),
            f32::from_ne_bytes([q[12], q[13], q[14], q[15]]),
        ]
    }
    #[inline]
    fn write_px(row: &mut [u8], off: usize, px: Px<Self>) {
        let mut q = [0u8; 16];
        q[0..4].copy_from_slice(&px[0].to_ne_bytes());
        q[4..8].copy_from_slice(&px[1].to_ne_bytes());
        q[8..12].copy_from_slice(&px[2].to_ne_bytes());
        q[12..16].copy_from_slice(&px[3].to_ne_bytes());
        // SAFETY: caller guarantees `off + 16 <= row.len()`; one unaligned
        // 16-byte store (the legacy `out_row[x] = pixel` struct store).
        unsafe { (row.as_mut_ptr().add(off) as *mut [u8; 16]).write_unaligned(q) };
    }
}

/// A pixel as `[alpha, red, green, blue]` (memory order ARGB).
type Px<T> = [T; 4];
const A: usize = 0;
const R: usize = 1;
const G: usize = 2;
const B: usize = 3;

#[inline]
fn transparent<T: Ch>() -> Px<T> {
    [T::ZERO, T::ZERO, T::ZERO, T::ZERO]
}

/// Pixel load: one unaligned whole-pixel load (the legacy `row[x0]` struct
/// copy), via `T::read_px`. `T::SIZE` is a monomorphization constant, so the
/// offset arithmetic is strength-reduced and the access compiles to a single
/// load (u32 for 8bpc, u64 for 16bpc, 16 bytes for 32bpc) — matching the
/// legacy struct access.
///
/// # Safety of the unchecked access (SUPERVISION §5.2: pre-validated rows)
///
/// Every call site validates the pixel coordinates against the buffer's
/// `width`/`height` before loading (`sample_bilinear` guards each corner
/// with `in_bounds_XX`, `RowSampler::sample` with `x_in`/row presence), and
/// `render()`'s validation guarantees `data.len() >= stride * height` with
/// `stride >= width * 4 * T::SIZE`. For a validated coordinate
/// (`off = y * stride + x * 4 * T::SIZE`, `0 <= x < width`,
/// `0 <= y < height`) this gives `off + 4 * T::SIZE <= data.len()`, so the
/// slice-bounds check is redundant with those preconditions. The `RowSampler`
/// row slices keep the same invariant relative to their own length (their
/// slice extends to the end of the input buffer and `x < width` bounds the
/// offset well below it).
#[inline]
fn load_at<T: Ch>(data: &[u8], off: usize) -> Px<T> {
    T::read_px(data, off)
}

#[inline]
fn row_offset<T: Ch>(stride: usize, x: i32, y: i32) -> usize {
    y as usize * stride + x as usize * 4 * T::SIZE
}

/// Pixel store: one unaligned whole-pixel store into the destination row
/// (matches the legacy `out_row[x] = pixel` struct store; no staging copy).
///
/// # Safety of the unchecked access (SUPERVISION §5.2)
///
/// Every call site stores at `x` from a `0..width` loop counter, and the
/// output rows come from `chunks_mut(out_stride)` of the buffer validated by
/// `render()` (`out_stride >= width * 4 * T::SIZE`), so
/// `x * 4 * T::SIZE + 4 * T::SIZE <= out_stride` always holds and the slice
/// bounds check is redundant with those preconditions.
#[inline]
fn store_at<T: Ch>(row: &mut [u8], x: usize, px: Px<T>) {
    T::write_px(row, x * 4 * T::SIZE, px);
}

/// Raw whole-pixel copy, `src[src_off..]` -> `dst[dst_off..]` (one unaligned
/// load + one unaligned store). Byte-exact by construction: the fast-path
/// pixel is stored unmodified, so this copies exactly the bytes that
/// `load_at` + `store_at` would round-trip through the channel type —
/// without the extract/recompose chain between the load and the store.
///
/// # Safety of the unchecked access (SUPERVISION §5.2)
///
/// Call sites validate the source coordinate (`0 <= x0 < input_width`,
/// row in bounds) and the destination loop counter (`x < width`); both
/// buffers satisfy `len >= stride * height` with `stride >= width * 4 *
/// T::SIZE` (validated by `render()`), so
/// `src_off + 4 * T::SIZE <= src.len()` and
/// `dst_off + 4 * T::SIZE <= dst.len()` hold.
#[inline]
unsafe fn copy_pixel<T: Ch>(src: &[u8], src_off: usize, dst: &mut [u8], dst_off: usize) {
    debug_assert!(src_off + 4 * T::SIZE <= src.len());
    debug_assert!(dst_off + 4 * T::SIZE <= dst.len());
    match T::SIZE {
        1 => {
            let w = unsafe { (src.as_ptr().add(src_off) as *const u32).read_unaligned() };
            unsafe { (dst.as_mut_ptr().add(dst_off) as *mut u32).write_unaligned(w) };
        }
        2 => {
            let q = unsafe { (src.as_ptr().add(src_off) as *const u64).read_unaligned() };
            unsafe { (dst.as_mut_ptr().add(dst_off) as *mut u64).write_unaligned(q) };
        }
        _ => {
            let q = unsafe { (src.as_ptr().add(src_off) as *const [u8; 16]).read_unaligned() };
            unsafe { (dst.as_mut_ptr().add(dst_off) as *mut [u8; 16]).write_unaligned(q) };
        }
    }
}

/// Whole-row shifted fast path (legacy: `out_row[x] = sampler.Sample(sx)`
/// with a constant `sy`). When the direct row wins the loop-invariant
/// row-dominance test (`RowSampler::direct`, resolved in `setup`), the
/// legacy per-pixel `Sample` reduces to a whole-pixel struct copy
/// (`row0[x0]` stored to `out_row[x]`); this loop keeps the legacy
/// per-pixel float accumulation of `sample_x` (byte-exact) and uses the
/// raw pixel copy above, falling back to the full sampler per pixel for
/// fractional coordinates — the legacy fast-path condition (`fx < EPSILON`
/// and in bounds) is re-checked per pixel exactly like the reference.
///
/// # Safety
///
/// Same preconditions as the surrounding row processing: `input`/`in_stride`
/// and `rows` describe buffers validated by `render()`; `sampler.direct`
/// rows come from `RowSampler::setup` (validated row index); per pixel the
/// source coordinate is validated before `copy_pixel` and `store_at`'s
/// loop-counter invariant holds. The sampler is already set up by the
/// caller with `sy = sample_y ± shift_vec_y` (the legacy expression).
#[inline]
fn sample_row_fast_shift<T: Ch>(
    sampler: &RowSampler<T>,
    ctx: &KCtx,
    out_row: &mut [u8],
    sign: f32,
    mut sample_x: f32,
) {
    // Multiplying by ±1.0 only manipulates the sign bit — bit-exact for
    // all inputs, so `sample_x + sign * shift_vec_x` matches the legacy
    // `sample_x ± shift_vec_x` per pixel.
    let shift_vec_x = sign * ctx.shift_vec_x;
    if let Some(src_row) = sampler.direct {
        for x in 0..ctx.width {
            let sx = sample_x + shift_vec_x;
            let x0f = legacy_floor(sx);
            if sx - x0f < EPSILON && x0f >= 0.0 && x0f < ctx.input_width_f {
                // SAFETY: see `copy_pixel` (validated coordinate, loop
                // counter `x < ctx.width`).
                let x0 = unsafe { coord_index(x0f) };
                unsafe {
                    copy_pixel::<T>(
                        src_row,
                        x0 as usize * 4 * T::SIZE,
                        out_row,
                        x as usize * 4 * T::SIZE,
                    );
                }
            } else {
                let px = sampler.sample(sx);
                store_at::<T>(out_row, x as usize, px);
            }
            sample_x += 1.0;
        }
    } else {
        for x in 0..ctx.width {
            let sx = sample_x + shift_vec_x;
            let px = sampler.sample(sx);
            store_at::<T>(out_row, x as usize, px);
            sample_x += 1.0;
        }
    }
}

// ---------------------------------------------------------------------------
// Sampling (ports of SampleBilinear / FastRowSampler / BlendPixels)
// ---------------------------------------------------------------------------

/// Convert an integer-valued coordinate float to an index, without the
/// saturating-cast checks of `as` (the legacy x86 code is a plain
/// `cvttss2si`). Matches the legacy behavior bit-for-bit for every value
/// that passes the surrounding bounds checks: those checks are done on the
/// float (`v >= 0.0 && v < limit_f`) and `render()` caps dimensions at
/// `MAX_DIMENSION`, so a validated `v` is an exact integer in `0..limit`.
///
/// # Safety
///
/// `0.0 <= v` and `v < 16384.0` (MAX_DIMENSION) must hold — every caller
/// validates the coordinate against `width as f32` / `height as f32`
/// immediately before this call. The truncation is then exact and in range.
#[inline]
unsafe fn coord_index(v: f32) -> i32 {
    unsafe { v.to_int_unchecked::<i32>() }
}

/// Port of `SampleBilinear<Pixel>` (legacy `static inline`: keep it inlined
/// here too, so the per-pixel call overhead does not dominate the kernel).
///
/// Coordinate handling: the legacy code casts `floorf` results with
/// `static_cast<int>` (x86: plain trunc) and bounds-checks the integer.
/// This port bounds-checks the float (`x0f >= 0.0 && x0f < width_f`)
/// and only converts validated coordinates (see `coord_index`), which avoids
/// the saturating-cast instruction sequence of Rust `as` on the hot path.
/// The two formulations are equivalent for every input: a validated float is
/// an exact integer in range, and an out-of-range/NaN/inf coordinate is
/// rejected by both (transparent pixel), so the rendered output is
/// identical for all inputs including non-finite ones.
///
/// Platform limitation (review 2027-01-01): the non-finite-coordinate
/// equivalence argument above is stated against the legacy **x86** code
/// (`static_cast<int>` = plain `cvttss2si` trunc, x87/SSE semantics). The
/// legacy binary was only ever built and golden-verified on x86-64; what the
/// legacy kernel would do with non-finite coordinates on ARM (e.g. `fcvtzs`
/// saturating semantics in an ARM build of the same source) is outside the
/// verified contract and not guaranteed. The AE hosts this port targets
/// (win x64 / mac arm64) run the Rust core, whose behavior is
/// input-exact for all inputs; only the *legacy* side of the comparison is
/// x86-scoped.
#[inline(always)]
fn sample_bilinear<T: Ch>(
    input: &[u8],
    stride: usize,
    width_f: f32,
    height_f: f32,
    xf: f32,
    yf: f32,
) -> Px<T> {
    // Get integer and fractional parts.
    let x0f = legacy_floor(xf);
    let y0f = legacy_floor(yf);
    let fx = xf - x0f;
    let fy = yf - y0f;

    // Fast path: coordinate is (nearly) integer. The legacy code returns
    // transparent when this coordinate is out of bounds (no bilinear).
    if fx < EPSILON && fy < EPSILON {
        if x0f >= 0.0 && x0f < width_f && y0f >= 0.0 && y0f < height_f {
            // SAFETY: both coordinates passed the float bounds checks
            // (0.0 <= v < dimension <= MAX_DIMENSION).
            let (x0, y0) = unsafe { (coord_index(x0f), coord_index(y0f)) };
            return load_at::<T>(input, row_offset::<T>(stride, x0, y0));
        }
        return transparent();
    }

    let x1f = x0f + 1.0;
    let y1f = y0f + 1.0;

    let in_bounds_00 = x0f >= 0.0 && x0f < width_f && y0f >= 0.0 && y0f < height_f;
    let in_bounds_10 = x1f >= 0.0 && x1f < width_f && y0f >= 0.0 && y0f < height_f;
    let in_bounds_01 = x0f >= 0.0 && x0f < width_f && y1f >= 0.0 && y1f < height_f;
    let in_bounds_11 = x1f >= 0.0 && x1f < width_f && y1f >= 0.0 && y1f < height_f;

    if !in_bounds_00 && !in_bounds_10 && !in_bounds_01 && !in_bounds_11 {
        return transparent();
    }

    // SAFETY: each conversion is guarded by the matching in_bounds_XX check
    // above (0.0 <= v < dimension <= MAX_DIMENSION).
    let (x0, x1, y0, y1) = unsafe {
        (
            if in_bounds_00 || in_bounds_01 {
                coord_index(x0f)
            } else {
                0
            },
            if in_bounds_10 || in_bounds_11 {
                coord_index(x1f)
            } else {
                0
            },
            if in_bounds_00 || in_bounds_10 {
                coord_index(y0f)
            } else {
                0
            },
            if in_bounds_01 || in_bounds_11 {
                coord_index(y1f)
            } else {
                0
            },
        )
    };

    let p00 = if in_bounds_00 {
        load_at::<T>(input, row_offset::<T>(stride, x0, y0))
    } else {
        transparent()
    };
    let p10 = if in_bounds_10 {
        load_at::<T>(input, row_offset::<T>(stride, x1, y0))
    } else {
        transparent()
    };
    let p01 = if in_bounds_01 {
        load_at::<T>(input, row_offset::<T>(stride, x0, y1))
    } else {
        transparent()
    };
    let p11 = if in_bounds_11 {
        load_at::<T>(input, row_offset::<T>(stride, x1, y1))
    } else {
        transparent()
    };

    // Bilinear weights.
    let inv_fx = 1.0 - fx;
    let inv_fy = 1.0 - fy;
    let w00 = inv_fx * inv_fy;
    let w10 = fx * inv_fy;
    let w01 = inv_fx * fy;
    let w11 = fx * fy;

    let a00 = p00[A].to_f();
    let a10 = p10[A].to_f();
    let a01 = p01[A].to_f();
    let a11 = p11[A].to_f();

    let mut total_weight = 0.0f32;
    let mut r = 0.0f32;
    let mut g = 0.0f32;
    let mut b = 0.0f32;
    let mut a = 0.0f32;

    if a00 > ALPHA_THRESHOLD {
        let weight = w00 * a00;
        total_weight += weight;
        r += p00[R].to_f() * weight;
        g += p00[G].to_f() * weight;
        b += p00[B].to_f() * weight;
        a += a00 * w00;
    }
    if a10 > ALPHA_THRESHOLD {
        let weight = w10 * a10;
        total_weight += weight;
        r += p10[R].to_f() * weight;
        g += p10[G].to_f() * weight;
        b += p10[B].to_f() * weight;
        a += a10 * w10;
    }
    if a01 > ALPHA_THRESHOLD {
        let weight = w01 * a01;
        total_weight += weight;
        r += p01[R].to_f() * weight;
        g += p01[G].to_f() * weight;
        b += p01[B].to_f() * weight;
        a += a01 * w01;
    }
    if a11 > ALPHA_THRESHOLD {
        let weight = w11 * a11;
        total_weight += weight;
        r += p11[R].to_f() * weight;
        g += p11[G].to_f() * weight;
        b += p11[B].to_f() * weight;
        a += a11 * w11;
    }

    if total_weight > ALPHA_THRESHOLD {
        let inv_weight = 1.0 / total_weight;
        [
            T::from_f(a),
            T::from_f(r * inv_weight),
            T::from_f(g * inv_weight),
            T::from_f(b * inv_weight),
        ]
    } else {
        transparent()
    }
}

/// Port of `FastRowSampler<Pixel>` (constant-Y row sampler).
struct RowSampler<'a, T: Ch> {
    /// Row that wins the direct (single-row) fast path, resolved once in
    /// `setup` from the loop-invariant `row0 && w0_y > WEIGHT_THRESHOLD` /
    /// `row1 && w1_y > WEIGHT_THRESHOLD` tests (legacy order preserved).
    direct: Option<&'a [u8]>,
    row0: Option<&'a [u8]>,
    row1: Option<&'a [u8]>,
    w0_y: f32,
    w1_y: f32,
    width_f: f32,
    _px: PhantomData<T>,
}

impl<'a, T: Ch> RowSampler<'a, T> {
    /// Port of `FastRowSampler::Setup`.
    ///
    /// Coordinate handling mirrors `sample_bilinear` (float bounds checks,
    /// `coord_index` conversion of validated values — see the equivalence
    /// note there).
    fn setup(input: &'a [u8], stride: usize, w_f: f32, h_f: f32, y: f32) -> Self {
        let y0f = legacy_floor(y);
        let y1f = y0f + 1.0;
        let fy = y - y0f;
        let w0_y = 1.0 - fy;
        let w1_y = fy;
        let row0 = if y0f >= 0.0 && y0f < h_f {
            // SAFETY: y0f passed the float bounds check
            // (0.0 <= y0f < h <= MAX_DIMENSION); the row start offset
            // y0 * stride is within the validated input buffer.
            let y0 = unsafe { coord_index(y0f) };
            Some(&input[y0 as usize * stride..])
        } else {
            None
        };
        let row1 = if y1f >= 0.0 && y1f < h_f {
            // SAFETY: same as row0 (validated 0.0 <= y1f < h).
            let y1 = unsafe { coord_index(y1f) };
            Some(&input[y1 as usize * stride..])
        } else {
            None
        };
        // Direct-row selection, hoisted out of the per-pixel loop: the legacy
        // `Sample` checks `row0 && w0_y > WEIGHT_THRESHOLD` then
        // `row1 && w1_y > WEIGHT_THRESHOLD` on every pixel, but both tests are
        // loop-invariant per row. The selection is equivalent to the legacy
        // per-pixel cascade for all inputs: row0 wins whenever it qualifies
        // (legacy order), row1 only when row0 does not qualify, and when
        // neither qualifies the fast path falls through to the general path
        // in both formulations (no float operation added or reordered).
        let direct = if w0_y > WEIGHT_THRESHOLD {
            row0
        } else if w1_y > WEIGHT_THRESHOLD {
            row1
        } else {
            None
        };
        RowSampler {
            direct,
            row0,
            row1,
            w0_y,
            w1_y,
            width_f: w_f,
            _px: PhantomData,
        }
    }

    /// Port of `FastRowSampler::Sample` (alpha-weighted interpolation).
    /// Coordinate handling mirrors `sample_bilinear` (float bounds checks +
    /// `coord_index`; equivalent for all inputs, see the note there).
    #[inline(always)]
    fn sample(&self, x: f32) -> Px<T> {
        let x0f = legacy_floor(x);
        let fx = x - x0f;

        // Fast path: X is (nearly) integer and one row dominates. The
        // row-dominance test is hoisted into `direct` (see `setup`); when the
        // coordinate is out of bounds — or no row qualifies — the legacy code
        // falls through to the general path (NOT transparent), so this does
        // the same.
        if fx < EPSILON {
            if let Some(row) = self.direct {
                if x0f >= 0.0 && x0f < self.width_f {
                    // SAFETY: x0f passed the float bounds check
                    // (0.0 <= x0f < width <= MAX_DIMENSION).
                    let x0 = unsafe { coord_index(x0f) };
                    return load_at::<T>(row, x0 as usize * 4 * T::SIZE);
                }
            }
        }

        let x1f = x0f + 1.0;
        let inv_fx = 1.0 - fx;

        let x0_in = x0f >= 0.0 && x0f < self.width_f;
        let x1_in = x1f >= 0.0 && x1f < self.width_f;

        if self.row0.is_none() && self.row1.is_none() {
            return transparent();
        }

        // SAFETY: guarded by the matching x0_in / x1_in checks
        // (0.0 <= v < width <= MAX_DIMENSION).
        let (x0, x1) = unsafe {
            (
                if x0_in { coord_index(x0f) } else { 0 },
                if x1_in { coord_index(x1f) } else { 0 },
            )
        };

        let mut total_weight = 0.0f32;
        let mut r = 0.0f32;
        let mut g = 0.0f32;
        let mut b = 0.0f32;
        let mut a = 0.0f32;

        // Contribution from row 0.
        if let Some(row0) = self.row0 {
            if x0_in {
                let p = load_at::<T>(row0, x0 as usize * 4 * T::SIZE);
                let pa = p[A].to_f();
                if pa > ALPHA_THRESHOLD {
                    let w = self.w0_y * inv_fx;
                    let weight = w * pa;
                    total_weight += weight;
                    r += p[R].to_f() * weight;
                    g += p[G].to_f() * weight;
                    b += p[B].to_f() * weight;
                    a += pa * w;
                }
            }
            if x1_in {
                let p = load_at::<T>(row0, x1 as usize * 4 * T::SIZE);
                let pa = p[A].to_f();
                if pa > ALPHA_THRESHOLD {
                    let w = self.w0_y * fx;
                    let weight = w * pa;
                    total_weight += weight;
                    r += p[R].to_f() * weight;
                    g += p[G].to_f() * weight;
                    b += p[B].to_f() * weight;
                    a += pa * w;
                }
            }
        }
        // Contribution from row 1.
        if let Some(row1) = self.row1 {
            if x0_in {
                let p = load_at::<T>(row1, x0 as usize * 4 * T::SIZE);
                let pa = p[A].to_f();
                if pa > ALPHA_THRESHOLD {
                    let w = self.w1_y * inv_fx;
                    let weight = w * pa;
                    total_weight += weight;
                    r += p[R].to_f() * weight;
                    g += p[G].to_f() * weight;
                    b += p[B].to_f() * weight;
                    a += pa * w;
                }
            }
            if x1_in {
                let p = load_at::<T>(row1, x1 as usize * 4 * T::SIZE);
                let pa = p[A].to_f();
                if pa > ALPHA_THRESHOLD {
                    let w = self.w1_y * fx;
                    let weight = w * pa;
                    total_weight += weight;
                    r += p[R].to_f() * weight;
                    g += p[G].to_f() * weight;
                    b += p[B].to_f() * weight;
                    a += pa * w;
                }
            }
        }

        if total_weight > ALPHA_THRESHOLD {
            let inv_weight = 1.0 / total_weight;
            [
                T::from_f(a),
                T::from_f(r * inv_weight),
                T::from_f(g * inv_weight),
                T::from_f(b * inv_weight),
            ]
        } else {
            transparent()
        }
    }
}

/// Port of `BlendPixels<Pixel>`: coverage 0 = pixel_a, 1 = pixel_b.
#[inline]
fn blend_pixels<T: Ch>(pixel_a: Px<T>, pixel_b: Px<T>, coverage: f32) -> Px<T> {
    let coverage = clamp_scalar(coverage, 0.0, 1.0);
    let inv_coverage = 1.0 - coverage;
    [
        T::from_f(pixel_a[A].to_f() * inv_coverage + pixel_b[A].to_f() * coverage),
        T::from_f(pixel_a[R].to_f() * inv_coverage + pixel_b[R].to_f() * coverage),
        T::from_f(pixel_a[G].to_f() * inv_coverage + pixel_b[G].to_f() * coverage),
        T::from_f(pixel_a[B].to_f() * inv_coverage + pixel_b[B].to_f() * coverage),
    ]
}

// ---------------------------------------------------------------------------
// Row-group processing (ports of ProcessRowsBoth / Forward / Backward)
// ---------------------------------------------------------------------------

/// Port of `StretchRenderContext<Pixel>`. `height` mirrors the legacy struct
/// field set (the row partitioning owns the output height, so it is unused).
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct KCtx {
    width: i32,
    height: i32,
    input_width: i32,
    input_height: i32,
    // Hoisted int->float conversions of the input dimensions: the legacy code
    // compares integer coordinates against `int width`/`int height`, this port
    // compares the float coordinate against the dimension as f32; the
    // conversion is loop-invariant, so it is computed once per frame instead
    // of (up to five) `cvtsi2ss` per pixel inside the inlined samplers.
    input_width_f: f32,
    input_height_f: f32,
    anchor_x: f32,
    anchor_y: f32,
    eff: f32,
    shift_vec_x: f32,
    shift_vec_y: f32,
    perp_x: f32,
    perp_y: f32,
    para_x: f32,
    para_y: f32,
    output_origin_x: f32,
    output_origin_y: f32,
}

/// Port of `ProcessRowsBoth`.
fn process_rows_both<T: Ch>(
    ctx: &KCtx,
    input: &[u8],
    in_stride: usize,
    rows: &mut [&mut [u8]],
    start_y: i32,
) {
    let eff = ctx.eff;
    let anchor_x_f = ctx.anchor_x;
    let anchor_y_f = ctx.anchor_y;

    for (j, out_row) in rows.iter_mut().enumerate() {
        let y = start_y + j as i32;
        let yf_output = y as f32;
        let yf_input = yf_output - ctx.output_origin_y;

        let dy = yf_input - anchor_y_f;

        let dx0 = 0.0 - ctx.output_origin_x - anchor_x_f;
        let dxn = (ctx.width - 1) as f32 - ctx.output_origin_x - anchor_x_f;

        let base_perp = dy * ctx.perp_y;
        let dist0 = dx0 * ctx.perp_x + base_perp;
        let distn = dxn * ctx.perp_x + base_perp;

        // Legacy std::min/std::max comparison order (bug-for-bug NaN semantics).
        let row_min = if distn < dist0 { distn } else { dist0 };
        let row_max = if dist0 < distn { distn } else { dist0 };

        let base_para = dy * ctx.para_y;

        let mut sample_x = 0.0 - ctx.output_origin_x;
        let sample_y = yf_input;

        // Whole row on the negative side beyond the gap: shift in +direction.
        if row_max <= -eff {
            let sy = sample_y + ctx.shift_vec_y;
            let sampler =
                RowSampler::<T>::setup(input, in_stride, ctx.input_width_f, ctx.input_height_f, sy);
            sample_row_fast_shift::<T>(&sampler, ctx, out_row, 1.0, sample_x);
            continue;
        }

        // Whole row on the positive side beyond the gap: shift in -direction.
        if row_min >= eff {
            let sy = sample_y - ctx.shift_vec_y;
            let sampler =
                RowSampler::<T>::setup(input, in_stride, ctx.input_width_f, ctx.input_height_f, sy);
            sample_row_fast_shift::<T>(&sampler, ctx, out_row, -1.0, sample_x);
            continue;
        }

        // Whole row inside the gap: border sampling only.
        if row_min > -eff && row_max < eff {
            let mut proj_len = dx0 * ctx.para_x + base_para;
            for x in 0..ctx.width {
                let border_x = anchor_x_f + proj_len * ctx.para_x;
                let border_y = anchor_y_f + proj_len * ctx.para_y;
                let px = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                store_at::<T>(out_row, x as usize, px);
                proj_len += ctx.para_x;
            }
            continue;
        }

        // General case: mix of negative side, gap, and positive side.
        let mut dist = dist0;
        let mut proj_len = dx0 * ctx.para_x + base_para;

        let feather = FEATHER_AMOUNT;
        let eff_plus_feather = eff + feather;
        let eff_minus_feather = eff - feather;
        let neg_eff_plus_feather = -eff + feather;
        let neg_eff_minus_feather = -eff - feather;
        let feather_inv = 1.0 / (2.0 * feather);

        for x in 0..ctx.width {
            let border_x = anchor_x_f + proj_len * ctx.para_x;
            let border_y = anchor_y_f + proj_len * ctx.para_y;

            let px = if dist > eff_plus_feather {
                let sx = sample_x - ctx.shift_vec_x;
                let sy = sample_y - ctx.shift_vec_y;
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx,
                    sy,
                )
            } else if dist < neg_eff_minus_feather {
                let sx = sample_x + ctx.shift_vec_x;
                let sy = sample_y + ctx.shift_vec_y;
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx,
                    sy,
                )
            } else if dist > eff_minus_feather {
                let border_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                let sx_shifted = sample_x - ctx.shift_vec_x;
                let sy_shifted = sample_y - ctx.shift_vec_y;
                let shifted_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx_shifted,
                    sy_shifted,
                );
                let coverage = (dist - eff_minus_feather) * feather_inv;
                blend_pixels(border_pixel, shifted_pixel, coverage)
            } else if dist < neg_eff_plus_feather {
                let border_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                let sx_shifted = sample_x + ctx.shift_vec_x;
                let sy_shifted = sample_y + ctx.shift_vec_y;
                let shifted_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx_shifted,
                    sy_shifted,
                );
                let coverage = (neg_eff_plus_feather - dist) * feather_inv;
                blend_pixels(border_pixel, shifted_pixel, coverage)
            } else {
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                )
            };
            store_at::<T>(out_row, x as usize, px);

            sample_x += 1.0;
            dist += ctx.perp_x;
            proj_len += ctx.para_x;
        }
    }
}

/// Port of `ProcessRowsForward`.
fn process_rows_forward<T: Ch>(
    ctx: &KCtx,
    input: &[u8],
    in_stride: usize,
    rows: &mut [&mut [u8]],
    start_y: i32,
) {
    let eff = ctx.eff;
    let anchor_x_f = ctx.anchor_x;
    let anchor_y_f = ctx.anchor_y;

    for (j, out_row) in rows.iter_mut().enumerate() {
        let y = start_y + j as i32;
        let yf_output = y as f32;
        let yf_input = yf_output - ctx.output_origin_y;

        let dy = yf_input - anchor_y_f;

        let dx0 = 0.0 - ctx.output_origin_x - anchor_x_f;
        let dxn = (ctx.width - 1) as f32 - ctx.output_origin_x - anchor_x_f;

        let base_perp = dy * ctx.perp_y;
        let dist0 = dx0 * ctx.perp_x + base_perp;
        let distn = dxn * ctx.perp_x + base_perp;

        // Legacy std::min/std::max comparison order (bug-for-bug NaN semantics).
        let row_min = if distn < dist0 { distn } else { dist0 };
        let row_max = if dist0 < distn { distn } else { dist0 };

        let base_para = dy * ctx.para_y;

        let mut sample_x = 0.0 - ctx.output_origin_x;
        let sample_y = yf_input;

        // Whole row fully shifted (dist >= eff).
        if row_min >= eff {
            let sy = sample_y - ctx.shift_vec_y;
            let sampler =
                RowSampler::<T>::setup(input, in_stride, ctx.input_width_f, ctx.input_height_f, sy);
            sample_row_fast_shift::<T>(&sampler, ctx, out_row, -1.0, sample_x);
            continue;
        }

        // Whole row within the gap: border only.
        if row_min >= 0.0 && row_max < eff {
            let mut proj_len = dx0 * ctx.para_x + base_para;
            for x in 0..ctx.width {
                let border_x = anchor_x_f + proj_len * ctx.para_x;
                let border_y = anchor_y_f + proj_len * ctx.para_y;
                let px = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                store_at::<T>(out_row, x as usize, px);
                proj_len += ctx.para_x;
            }
            continue;
        }

        // General case.
        let mut dist = dist0;
        let mut proj_len = dx0 * ctx.para_x + base_para;

        let feather = FEATHER_AMOUNT;
        let eff_plus_feather = eff + feather;
        let eff_minus_feather = eff - feather;
        let feather_inv = 1.0 / (2.0 * feather);

        for x in 0..ctx.width {
            let border_x = anchor_x_f + proj_len * ctx.para_x;
            let border_y = anchor_y_f + proj_len * ctx.para_y;

            let px = if dist < -feather {
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sample_x,
                    sample_y,
                )
            } else if dist > eff_plus_feather {
                let sx = sample_x - ctx.shift_vec_x;
                let sy = sample_y - ctx.shift_vec_y;
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx,
                    sy,
                )
            } else if dist <= feather {
                let border_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                let original_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sample_x,
                    sample_y,
                );
                let t = (dist + feather) * feather_inv;
                blend_pixels(original_pixel, border_pixel, t)
            } else if dist > eff_minus_feather {
                let border_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                let sx_shifted = sample_x - ctx.shift_vec_x;
                let sy_shifted = sample_y - ctx.shift_vec_y;
                let shifted_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx_shifted,
                    sy_shifted,
                );
                let t = (dist - eff_minus_feather) * feather_inv;
                blend_pixels(border_pixel, shifted_pixel, t)
            } else {
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                )
            };

            store_at::<T>(out_row, x as usize, px);

            sample_x += 1.0;
            dist += ctx.perp_x;
            proj_len += ctx.para_x;
        }
    }
}

/// Port of `ProcessRowsBackward`.
fn process_rows_backward<T: Ch>(
    ctx: &KCtx,
    input: &[u8],
    in_stride: usize,
    rows: &mut [&mut [u8]],
    start_y: i32,
) {
    let eff = ctx.eff;
    let anchor_x_f = ctx.anchor_x;
    let anchor_y_f = ctx.anchor_y;

    for (j, out_row) in rows.iter_mut().enumerate() {
        let y = start_y + j as i32;
        let yf_output = y as f32;
        let yf_input = yf_output - ctx.output_origin_y;

        let dy = yf_input - anchor_y_f;

        let dx0 = 0.0 - ctx.output_origin_x - anchor_x_f;
        let dxn = (ctx.width - 1) as f32 - ctx.output_origin_x - anchor_x_f;

        let base_perp = dy * ctx.perp_y;
        let dist0 = dx0 * ctx.perp_x + base_perp;
        let distn = dxn * ctx.perp_x + base_perp;

        // Legacy std::min/std::max comparison order (bug-for-bug NaN semantics).
        let row_min = if distn < dist0 { distn } else { dist0 };
        let row_max = if dist0 < distn { distn } else { dist0 };

        let base_para = dy * ctx.para_y;

        let mut sample_x = 0.0 - ctx.output_origin_x;
        let sample_y = yf_input;

        // Whole row fully shifted (dist <= -eff).
        if row_max <= -eff {
            let sy = sample_y + ctx.shift_vec_y;
            let sampler =
                RowSampler::<T>::setup(input, in_stride, ctx.input_width_f, ctx.input_height_f, sy);
            sample_row_fast_shift::<T>(&sampler, ctx, out_row, 1.0, sample_x);
            continue;
        }

        // Whole row within the gap: border only.
        if row_min > -eff && row_max <= 0.0 {
            let mut proj_len = dx0 * ctx.para_x + base_para;
            for x in 0..ctx.width {
                let border_x = anchor_x_f + proj_len * ctx.para_x;
                let border_y = anchor_y_f + proj_len * ctx.para_y;
                let px = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                store_at::<T>(out_row, x as usize, px);
                proj_len += ctx.para_x;
            }
            continue;
        }

        // General case.
        let mut dist = dist0;
        let mut proj_len = dx0 * ctx.para_x + base_para;

        let feather = FEATHER_AMOUNT;
        let neg_eff_plus_feather = -eff + feather;
        let neg_eff_minus_feather = -eff - feather;
        let feather_inv = 1.0 / (2.0 * feather);

        for x in 0..ctx.width {
            let border_x = anchor_x_f + proj_len * ctx.para_x;
            let border_y = anchor_y_f + proj_len * ctx.para_y;

            let px = if dist > feather {
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sample_x,
                    sample_y,
                )
            } else if dist < neg_eff_minus_feather {
                let sx = sample_x + ctx.shift_vec_x;
                let sy = sample_y + ctx.shift_vec_y;
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx,
                    sy,
                )
            } else if dist >= -feather {
                let border_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                let original_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sample_x,
                    sample_y,
                );
                let t = (feather - dist) * feather_inv;
                blend_pixels(original_pixel, border_pixel, t)
            } else if dist < neg_eff_plus_feather {
                let border_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                );
                let sx_shifted = sample_x + ctx.shift_vec_x;
                let sy_shifted = sample_y + ctx.shift_vec_y;
                let shifted_pixel = sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    sx_shifted,
                    sy_shifted,
                );
                let t = (neg_eff_plus_feather - dist) * feather_inv;
                blend_pixels(border_pixel, shifted_pixel, t)
            } else {
                sample_bilinear::<T>(
                    input,
                    in_stride,
                    ctx.input_width_f,
                    ctx.input_height_f,
                    border_x,
                    border_y,
                )
            };

            store_at::<T>(out_row, x as usize, px);

            sample_x += 1.0;
            dist += ctx.perp_x;
            proj_len += ctx.para_x;
        }
    }
}

// ---------------------------------------------------------------------------
// Dispatch (port of RenderGeneric minus the SDK-owned parts)
// ---------------------------------------------------------------------------

/// Legacy `PF_COPY`-equivalent row copy for the `|shift| < 0.01` path.
/// Copies `min(width, input_width)` pixels of `min(height, input_height)` rows;
/// row padding is never touched.
#[allow(clippy::too_many_arguments)] // mirrors the legacy PF_COPY(src, dst) call sites
fn copy_rows<T: Ch>(
    input: &[u8],
    in_stride: usize,
    in_width: i32,
    in_height: i32,
    output: &mut [u8],
    out_stride: usize,
    width: i32,
    height: i32,
) {
    let w = in_width.min(width);
    let h = in_height.min(height);
    let bytes = w as usize * 4 * T::SIZE;
    for y in 0..h {
        let src = &input[y as usize * in_stride..y as usize * in_stride + bytes];
        let dst = &mut output[y as usize * out_stride..y as usize * out_stride + bytes];
        dst.copy_from_slice(src);
    }
}

/// Render dispatch: pure-buffer equivalent of the legacy `RenderGeneric<Pixel>`.
/// Buffer validation is done by the caller; this function only renders.
pub(crate) fn render_dispatch<T: Ch>(
    params: &RenderParams,
    input: &[u8],
    in_stride: usize,
    output: &mut [u8],
    out_stride: usize,
) {
    // Legacy order: sanitize, then copy-check, then halve for Both.
    let mut eff = params.shift_amount;
    if !eff.is_finite() {
        eff = 0.0;
    }
    if eff.abs() < COPY_THRESHOLD {
        copy_rows::<T>(
            input,
            in_stride,
            params.input_width,
            params.input_height,
            output,
            out_stride,
            params.width,
            params.height,
        );
        return;
    }
    if params.direction == Direction::Both {
        eff *= 0.5;
    }

    // Precompute vectors (legacy: std::sin/std::cos on f32, glibc sinf/cosf).
    let angle_rad = params.angle_deg * (core::f32::consts::PI / 180.0);
    let sn = angle_rad.sin();
    let cs = angle_rad.cos();
    let perp_x = -sn;
    let perp_y = cs;
    let shift_vec_x = perp_x * eff;
    let shift_vec_y = perp_y * eff;
    let para_x = cs;
    let para_y = sn;

    let ctx = KCtx {
        width: params.width,
        height: params.height,
        input_width: params.input_width,
        input_height: params.input_height,
        input_width_f: params.input_width as f32,
        input_height_f: params.input_height as f32,
        anchor_x: params.anchor_x,
        anchor_y: params.anchor_y,
        eff,
        shift_vec_x,
        shift_vec_y,
        perp_x,
        perp_y,
        para_x,
        para_y,
        output_origin_x: params.output_origin_x,
        output_origin_y: params.output_origin_y,
    };

    // Parallel row groups, same partitioning as the legacy std::thread loop.
    let height = params.height;
    let hw = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1);
    let num_threads = MAX_THREADS.min(hw.max(1)) as i32;
    let rows_per_thread = (height + num_threads - 1) / num_threads;

    let usable = out_stride * height as usize;
    let mut rows: Vec<&mut [u8]> = output[..usable].chunks_mut(out_stride).collect();
    let row_chunks = rows.chunks_mut(rows_per_thread.max(1) as usize);

    let direction = params.direction;
    std::thread::scope(|scope| {
        for (t, chunk) in row_chunks.enumerate() {
            let start_y = (t as i32) * rows_per_thread;
            if start_y >= height {
                break;
            }
            scope.spawn(move || match direction {
                Direction::Both => process_rows_both::<T>(&ctx, input, in_stride, chunk, start_y),
                Direction::Forward => {
                    process_rows_forward::<T>(&ctx, input, in_stride, chunk, start_y)
                }
                Direction::Backward => {
                    process_rows_backward::<T>(&ctx, input, in_stride, chunk, start_y)
                }
            });
        }
    });
}
