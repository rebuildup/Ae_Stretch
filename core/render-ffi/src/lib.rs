//! # render-ffi
//!
//! C ABI boundary for the 361do Stretch render core, materialized from the
//! common FFI skeleton (`/home/user/work/ae-plug/templates/render-ffi-skeleton.rs`,
//! SUPERVISION.md §5.2). Only `AcParams` and the kernel dispatch are product
//! specific; the status set, buffer validation, aliasing check and panic
//! containment idioms are kept identical across products.
//!
//! The host (C++) layer keeps SDK ownership: PF_CHECKOUT of the anchor point,
//! parameter unit conversion (angle `>> 16`, anchor `>> 16`, downsample
//! division), and AE world → `AcBuffer` mapping. This boundary validates all
//! geometry, contains panics, and never shares state across frames.

use std::panic::{catch_unwind, AssertUnwindSafe};

use render_core::{CoreError, Depth, Direction, RenderParams, MAX_DIMENSION};

/// Depth codes (must match host layer mapping).
pub const AC_DEPTH_8: u8 = 8;
pub const AC_DEPTH_16: u8 = 16;
pub const AC_DEPTH_32: u8 = 32;

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcGeometry {
    pub width: u32,
    pub height: u32,
    /// Bytes per row. Must be >= width * pixel_size. Any padding is preserved.
    pub row_bytes: usize,
}

#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcBuffer {
    pub ptr: *mut u8,
    pub geom: AcGeometry,
    /// 8: ARGB u8x4 (premultiplied), 16: ARGB u16x4 (AE 0..32768 scale),
    /// 32: ARGB f32x4. Channel order matches the AE SDK PF_Pixel field order.
    pub depth: u8,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcStatus {
    Ok = 0,
    NullArgument = 1,
    InvalidGeometry = 2,
    BufferTooSmall = 3,
    UnsupportedDepth = 4,
    Misaligned = 5,
    Aliased = 6,
    Overflow = 7,
    Panic = 8,
    Internal = 9,
}

/// Product parameters (all values already in legacy kernel units; host-side
/// unit conversion happens before this call).
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct AcParams {
    /// Effective shift in output pixels (post-downsample, pre-Both-halving).
    pub shift_amount: f32,
    /// Cut angle in degrees.
    pub angle_deg: f32,
    /// Direction popup value: 1 = Both, 2 = Forward, other = Backward
    /// (legacy else-branch semantics).
    pub direction: i32,
    /// Anchor point in input coordinates (host converts fixed >> 16).
    pub anchor_x: i32,
    /// Anchor point in input coordinates (host converts fixed >> 16).
    pub anchor_y: i32,
    /// Output origin (buffer expansion to the left), from in_data->output_origin_x.
    pub output_origin_x: f32,
    /// Output origin (buffer expansion upward), from in_data->output_origin_y.
    pub output_origin_y: f32,
    /// Input layer width in pixels (must match the input AcBuffer geometry).
    pub input_width: u32,
    /// Input layer height in pixels (must match the input AcBuffer geometry).
    pub input_height: u32,
}

pub const AC_ERR_CONTEXT: &str = "stretch_render_frame";

#[inline]
fn pixel_size(depth: u8) -> Result<usize, AcStatus> {
    match depth {
        AC_DEPTH_8 => Ok(4),
        AC_DEPTH_16 => Ok(8),
        AC_DEPTH_32 => Ok(16),
        _ => Err(AcStatus::UnsupportedDepth),
    }
}

fn depth_of(d: u8) -> Result<Depth, AcStatus> {
    match d {
        AC_DEPTH_8 => Ok(Depth::Bits8),
        AC_DEPTH_16 => Ok(Depth::Bits16),
        AC_DEPTH_32 => Ok(Depth::Bits32),
        _ => Err(AcStatus::UnsupportedDepth),
    }
}

/// Validate one buffer. SAFETY: `buf.ptr` is never dereferenced here; only
/// metadata is checked. The caller guarantees the pointer stays valid for the
/// duration of the call after validation succeeds.
fn validate_buffer(buf: &AcBuffer, who: &str) -> Result<BufferSliceInfo, AcStatus> {
    let _ = who;
    if buf.ptr.is_null() {
        return Err(AcStatus::NullArgument);
    }
    let px = pixel_size(buf.depth)?;
    if buf.geom.width == 0 || buf.geom.height == 0 {
        return Err(AcStatus::InvalidGeometry);
    }
    if buf.geom.width > MAX_DIMENSION as u32 || buf.geom.height > MAX_DIMENSION as u32 {
        // Legacy RenderGeneric rejects > 16384 with a bad-parameter error.
        return Err(AcStatus::InvalidGeometry);
    }
    // Overflow-checked row size and total size.
    let min_row = (buf.geom.width as usize)
        .checked_mul(px)
        .ok_or(AcStatus::Overflow)?;
    if buf.geom.row_bytes < min_row {
        return Err(AcStatus::BufferTooSmall);
    }
    let total = (buf.geom.row_bytes as u64)
        .checked_mul(buf.geom.height as u64)
        .ok_or(AcStatus::Overflow)?;
    if total > usize::MAX as u64 {
        return Err(AcStatus::Overflow);
    }
    // Alignment: at least 2-byte for depth16, 4-byte for depth32.
    let need_align = match buf.depth {
        AC_DEPTH_8 => 1,
        AC_DEPTH_16 => 2,
        _ => 4,
    };
    if !(buf.ptr as usize).is_multiple_of(need_align) {
        return Err(AcStatus::Misaligned);
    }
    Ok(BufferSliceInfo {
        ptr: buf.ptr,
        width: buf.geom.width,
        height: buf.geom.height,
        row_bytes: buf.geom.row_bytes,
        depth: buf.depth,
        px,
    })
}

struct BufferSliceInfo {
    ptr: *mut u8,
    width: u32,
    height: u32,
    row_bytes: usize,
    // `depth`/`px` mirror the common skeleton's slice info; the dispatch reads
    // the depth from the AcBuffer itself.
    #[allow(dead_code)]
    depth: u8,
    #[allow(dead_code)]
    px: usize,
}

fn check_no_alias(inb: &BufferSliceInfo, outb: &BufferSliceInfo) -> Result<(), AcStatus> {
    let in_start = inb.ptr as usize;
    let in_end = in_start + inb.row_bytes * inb.height as usize;
    let out_start = outb.ptr as usize;
    let out_end = out_start + outb.row_bytes * outb.height as usize;
    if in_start < out_end && out_start < in_end {
        return Err(AcStatus::Aliased);
    }
    Ok(())
}

/// Panic containment wrapper shared by the entry point (unit tested with a
/// deliberately panicking closure in `tests/panic_containment.rs`).
fn run_contained(f: impl FnOnce() -> Result<(), AcStatus>) -> AcStatus {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(())) => AcStatus::Ok,
        Ok(Err(e)) => e,
        Err(_) => AcStatus::Panic,
    }
}

/// Entry point. `err`, when non-null, always receives the same status as the
/// return value.
///
/// # Safety
/// - `params` must be null or point to a valid `AcParams` for the whole call.
/// - `input`/`output` must be null or point to valid `AcBuffer` whose `ptr`
///   is valid for `row_bytes * height` bytes (aligned per depth) for the
///   whole call.
/// - Buffers must not be mutated concurrently from other threads.
/// - `output` and `input` must not alias.
#[no_mangle]
pub unsafe extern "C" fn stretch_render_frame(
    params: *const AcParams,
    input: *const AcBuffer,
    output: *mut AcBuffer,
    err: *mut AcStatus,
) -> AcStatus {
    let set_err = |status: AcStatus| {
        if !err.is_null() {
            unsafe { *err = status };
        }
        status
    };
    if params.is_null() || input.is_null() || output.is_null() {
        return set_err(AcStatus::NullArgument);
    }
    let params = unsafe { &*params };
    let in_buf = unsafe { &*input };
    let out_buf = unsafe { &*output };

    let in_info = match validate_buffer(in_buf, "input") {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    let out_info = match validate_buffer(out_buf, "output") {
        Ok(i) => i,
        Err(e) => return set_err(e),
    };
    if in_buf.depth != out_buf.depth {
        return set_err(AcStatus::UnsupportedDepth);
    }
    if let Err(e) = check_no_alias(&in_info, &out_info) {
        return set_err(e);
    }
    if params.input_width != in_info.width || params.input_height != in_info.height {
        return set_err(AcStatus::InvalidGeometry);
    }

    let depth = match depth_of(in_buf.depth) {
        Ok(d) => d,
        Err(e) => return set_err(e),
    };

    // SAFETY: pointers are validated above and guaranteed by the caller to
    // stay valid and unshared for the duration of this call.
    let result = run_contained(|| unsafe {
        let in_len = in_info.row_bytes * in_info.height as usize;
        let out_len = out_info.row_bytes * out_info.height as usize;
        let in_slice = std::slice::from_raw_parts(in_info.ptr, in_len);
        let out_slice = std::slice::from_raw_parts_mut(out_info.ptr, out_len);
        let rp = RenderParams {
            shift_amount: params.shift_amount,
            angle_deg: params.angle_deg,
            direction: Direction::from_popup_value(params.direction),
            anchor_x: params.anchor_x as f32,
            anchor_y: params.anchor_y as f32,
            output_origin_x: params.output_origin_x,
            output_origin_y: params.output_origin_y,
            width: out_info.width as i32,
            height: out_info.height as i32,
            input_width: in_info.width as i32,
            input_height: in_info.height as i32,
        };
        match render_core::render(
            &rp,
            depth,
            in_slice,
            in_info.row_bytes,
            out_slice,
            out_info.row_bytes,
        ) {
            Ok(()) => Ok(()),
            Err(e) => Err(match e {
                CoreError::InvalidGeometry => AcStatus::InvalidGeometry,
                CoreError::BufferTooSmall | CoreError::BufferTooSmallTotal => {
                    AcStatus::BufferTooSmall
                }
                CoreError::TooLarge => AcStatus::Overflow,
            }),
        }
    });

    set_err(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panic_containment_maps_to_panic_status() {
        let status = run_contained(|| panic!("injected"));
        assert_eq!(status, AcStatus::Panic);
    }

    #[test]
    fn contained_success_and_error_mapping() {
        assert_eq!(run_contained(|| Ok(())), AcStatus::Ok);
        assert_eq!(
            run_contained(|| Err(AcStatus::BufferTooSmall)),
            AcStatus::BufferTooSmall
        );
    }
}
