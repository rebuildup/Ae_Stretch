//! # render-core
//!
//! Pure render kernel for the `361do Stretch` effect, ported byte-for-byte
//! from the legacy C++ implementation (`ref/legacy/Stretch.cpp`, baseline
//! `41813e7`). It has no After Effects SDK dependency and no global mutable
//! state; every public entry point is `Send`/`Sync` safe.
//!
//! Compatibility contract (see `docs/spec/render-core-contract.md`):
//! - Pixel memory order is ARGB (`PF_Pixel` field order: alpha, red, green, blue).
//! - 8bpc: `u8` channels, 16bpc: `u16` channels in the AE `0..=32768` scale,
//!   32bpc: `f32` channels. All buffers are premultiplied.
//! - Direction `Both` halves the effective shift; any direction other than
//!   `Forward` renders the `Backward` geometry (legacy else-branch semantics).
//! - `|effective_shift| < 0.01` copies the input to the output row-wise
//!   (legacy `PF_COPY` path); non-finite effective shift is treated as 0.

pub mod kernel;

/// Render depth of a buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    /// 8 bits per channel, `u8x4` ARGB.
    Bits8,
    /// 16 bits per channel, `u16x4` ARGB in the AE `0..=32768` scale.
    Bits16,
    /// 32 bits per channel float, `f32x4` ARGB.
    Bits32,
}

impl Depth {
    /// Bytes per pixel for this depth (matches the legacy pixel structs).
    #[inline]
    pub fn pixel_bytes(self) -> usize {
        match self {
            Depth::Bits8 => 4,
            Depth::Bits16 => 8,
            Depth::Bits32 => 16,
        }
    }
}

/// Shift direction (legacy `Direction` popup, 1-based).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// Popup value 1: shift both ways from the cut (effective shift halved).
    Both,
    /// Popup value 2: forward shift.
    Forward,
    /// Popup value 3 (and the legacy else-branch for any other value).
    Backward,
}

impl Direction {
    /// Legacy popup value (1-based) for this direction.
    #[inline]
    pub fn popup_value(self) -> i32 {
        match self {
            Direction::Both => 1,
            Direction::Forward => 2,
            Direction::Backward => 3,
        }
    }

    /// Legacy dispatch semantics: 1 -> Both, 2 -> Forward, anything else -> Backward.
    #[inline]
    pub fn from_popup_value(value: i32) -> Direction {
        match value {
            1 => Direction::Both,
            2 => Direction::Forward,
            _ => Direction::Backward,
        }
    }
}

/// Kernel parameters. All values are already in the units the legacy kernel
/// consumed: the host layer owns SDK unit conversion (angle `>> 16`, anchor
/// `>> 16`, downsample division, PF_CHECKOUT).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RenderParams {
    /// Effective shift in output pixels (post-downsample, pre-Both-halving).
    pub shift_amount: f32,
    /// Cut angle in degrees.
    pub angle_deg: f32,
    /// Shift direction.
    pub direction: Direction,
    /// Anchor point in input image coordinates.
    pub anchor_x: f32,
    /// Anchor point in input image coordinates.
    pub anchor_y: f32,
    /// Output origin relative to the input (buffer expansion to the left).
    pub output_origin_x: f32,
    /// Output origin relative to the input (buffer expansion upward).
    pub output_origin_y: f32,
    /// Output buffer width in pixels.
    pub width: i32,
    /// Output buffer height in pixels.
    pub height: i32,
    /// Input buffer width in pixels.
    pub input_width: i32,
    /// Input buffer height in pixels.
    pub input_height: i32,
}

/// Validation / runtime failure of a render call (mirrors the FFI status set).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreError {
    /// Width or height is zero, or the params/buffer geometry disagrees.
    InvalidGeometry,
    /// A row stride is smaller than `width * pixel_bytes`.
    BufferTooSmall,
    /// A buffer is shorter than `row_bytes * height`.
    BufferTooSmallTotal,
    /// A dimension exceeds the legacy 16384 limit.
    TooLarge,
}

impl core::fmt::Display for CoreError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let msg = match self {
            CoreError::InvalidGeometry => "invalid geometry",
            CoreError::BufferTooSmall => "row stride smaller than one pixel row",
            CoreError::BufferTooSmallTotal => "buffer shorter than row_bytes * height",
            CoreError::TooLarge => "dimension exceeds the legacy 16384 limit",
        };
        f.write_str(msg)
    }
}

impl std::error::Error for CoreError {}

/// Legacy maximum dimensions (`MAX_WIDTH` / `MAX_HEIGHT` in RenderGeneric).
pub const MAX_DIMENSION: i32 = 16384;

/// Render one frame.
///
/// `input` / `output` are raw byte buffers with the given row strides
/// (`in_stride` / `out_stride`, in bytes). Row padding is never read or
/// written. The buffers must not alias.
///
/// # Errors
/// Returns a [`CoreError`] when the geometry is invalid or a buffer is too
/// small; the output buffer is left untouched in that case.
pub fn render(
    params: &RenderParams,
    depth: Depth,
    input: &[u8],
    in_stride: usize,
    output: &mut [u8],
    out_stride: usize,
) -> Result<(), CoreError> {
    validate(params, depth, input, in_stride, output, out_stride)?;
    match depth {
        Depth::Bits8 => kernel::render_dispatch::<u8>(params, input, in_stride, output, out_stride),
        Depth::Bits16 => {
            kernel::render_dispatch::<u16>(params, input, in_stride, output, out_stride)
        }
        Depth::Bits32 => {
            kernel::render_dispatch::<f32>(params, input, in_stride, output, out_stride)
        }
    }
    Ok(())
}

fn validate(
    params: &RenderParams,
    depth: Depth,
    input: &[u8],
    in_stride: usize,
    output: &mut [u8],
    out_stride: usize,
) -> Result<(), CoreError> {
    if params.width <= 0
        || params.height <= 0
        || params.input_width <= 0
        || params.input_height <= 0
    {
        return Err(CoreError::InvalidGeometry);
    }
    if params.width > MAX_DIMENSION
        || params.height > MAX_DIMENSION
        || params.input_width > MAX_DIMENSION
        || params.input_height > MAX_DIMENSION
    {
        return Err(CoreError::TooLarge);
    }
    let px = depth.pixel_bytes();
    let min_in = params.input_width as usize * px;
    if in_stride < min_in {
        return Err(CoreError::BufferTooSmall);
    }
    let need_in = in_stride
        .checked_mul(params.input_height as usize)
        .ok_or(CoreError::TooLarge)?;
    if input.len() < need_in {
        return Err(CoreError::BufferTooSmallTotal);
    }
    let min_out = params.width as usize * px;
    if out_stride < min_out {
        return Err(CoreError::BufferTooSmall);
    }
    let need_out = out_stride
        .checked_mul(params.height as usize)
        .ok_or(CoreError::TooLarge)?;
    if output.len() < need_out {
        return Err(CoreError::BufferTooSmallTotal);
    }
    Ok(())
}
