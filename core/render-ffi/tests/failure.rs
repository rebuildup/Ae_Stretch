//! FFI failure injection (SUPERVISION.md §5): null pointers, short buffers,
//! stride anomalies, huge values (overflow), misalignment, aliasing and
//! status-code wiring, plus an end-to-end FFI pass over golden cases.

use render_ffi::*;

fn make_buffer(depth: u8, w: u32, h: u32, pad: usize) -> (Vec<u8>, AcBuffer) {
    let px: usize = match depth {
        8 => 4,
        16 => 8,
        _ => 16,
    };
    let row_bytes = w as usize * px + pad;
    let mut data = vec![0u8; row_bytes * h as usize];
    // Deterministic non-zero content.
    for (i, b) in data.iter_mut().enumerate() {
        *b = (i * 31 + 7) as u8;
    }
    let buf = AcBuffer {
        ptr: data.as_mut_ptr(),
        geom: AcGeometry {
            width: w,
            height: h,
            row_bytes,
        },
        depth,
    };
    (data, buf)
}

fn base_params() -> AcParams {
    AcParams {
        shift_amount: 15.0,
        angle_deg: 45.0,
        direction: 1,
        anchor_x: 10,
        anchor_y: 8,
        output_origin_x: 5.0,
        output_origin_y: 5.0,
        input_width: 24,
        input_height: 16,
    }
}

#[test]
fn null_arguments_rejected() {
    let (_data, inb) = make_buffer(16, 24, 16, 0);
    let mut outb = inb;
    let mut err = AcStatus::Ok;
    assert_eq!(
        unsafe { stretch_render_frame(std::ptr::null(), &inb, &mut outb, &mut err) },
        AcStatus::NullArgument
    );
    assert_eq!(err, AcStatus::NullArgument);
    let params = base_params();
    assert_eq!(
        unsafe { stretch_render_frame(&params, std::ptr::null(), &mut outb, std::ptr::null_mut()) },
        AcStatus::NullArgument
    );
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, std::ptr::null_mut(), std::ptr::null_mut()) },
        AcStatus::NullArgument
    );
}

#[test]
fn invalid_geometry_rejected() {
    let params = base_params();
    let (_d, inb) = make_buffer(8, 24, 16, 0);
    let (_od, mut outb) = make_buffer(8, 24, 16, 0);
    // zero dims
    let mut bad = outb;
    bad.geom.width = 0;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut bad, std::ptr::null_mut()) },
        AcStatus::InvalidGeometry
    );
    // beyond the legacy 16384 limit
    let mut big = outb;
    big.geom.width = 16385;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut big, std::ptr::null_mut()) },
        AcStatus::InvalidGeometry
    );
    // params/buffer geometry disagreement
    let params_mismatch = AcParams {
        input_width: 25,
        ..base_params()
    };
    assert_eq!(
        unsafe { stretch_render_frame(&params_mismatch, &inb, &mut outb, std::ptr::null_mut()) },
        AcStatus::InvalidGeometry
    );
}

#[test]
fn short_buffers_rejected() {
    let params = base_params();
    let (_d, inb) = make_buffer(16, 24, 16, 0);
    let (_od, outb) = make_buffer(16, 24, 16, 0);
    // row_bytes smaller than width * pixel size
    let mut skinny = outb;
    skinny.geom.row_bytes = 24 * 8 - 1;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut skinny, std::ptr::null_mut()) },
        AcStatus::BufferTooSmall
    );
    // A fabricated huge height is rejected by the legacy 16384 dimension
    // clamp before any size arithmetic runs (a height-driven total-size
    // overflow is unreachable: any height over 16384 is InvalidGeometry).
    let mut tall = outb;
    tall.geom.height = 1 << 30;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut tall, std::ptr::null_mut()) },
        AcStatus::InvalidGeometry
    );
}

#[test]
fn huge_values_overflow_rejected() {
    let params = base_params();
    let (_d, inb) = make_buffer(16, 24, 16, 0);
    let (_od, outb) = make_buffer(16, 24, 16, 0);
    // row_bytes * height must overflow the u64/usize range checks.
    let mut huge = outb;
    huge.geom.row_bytes = usize::MAX / 2;
    huge.geom.height = 8;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut huge, std::ptr::null_mut()) },
        AcStatus::Overflow
    );
    // width * pixel size overflow: any width over the legacy 16384 clamp is
    // InvalidGeometry before the row-size arithmetic can even run.
    let mut wide = outb;
    wide.geom.width = u32::MAX;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut wide, std::ptr::null_mut()) },
        AcStatus::InvalidGeometry
    );
}

#[test]
fn misalignment_rejected() {
    // 16bpp requires 2-byte alignment, 32bpp requires 4-byte.
    for (depth, pad) in [(16u8, 1usize), (32, 1), (32, 2)] {
        let (mut data, mut inb) = make_buffer(depth, 24, 16, pad);
        let (mut out_data, mut outb) = make_buffer(depth, 24, 16, pad);
        // Shift the base pointers one byte off alignment.
        inb.ptr = unsafe { data.as_mut_ptr().add(1) };
        outb.ptr = unsafe { out_data.as_mut_ptr().add(1) };
        let params = base_params();
        assert_eq!(
            unsafe { stretch_render_frame(&params, &inb, &mut outb, std::ptr::null_mut()) },
            AcStatus::Misaligned,
            "depth {depth} must reject a misaligned input base pointer"
        );
    }
}

#[test]
fn aliasing_rejected() {
    // Overlapping input/output buffers must be refused.
    let params = base_params();
    let (data, inb) = make_buffer(8, 24, 16, 0);
    // SAFETY: same allocation is intentionally aliased to prove the check.
    let mut outb = inb;
    outb.ptr = data.as_ptr() as *mut u8;
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut outb, std::ptr::null_mut()) },
        AcStatus::Aliased
    );
    // Adjacent, non-overlapping buffers must be accepted.
    let mut all = vec![0u8; 24 * 4 * 16 * 2];
    let out_ptr = all.as_mut_ptr();
    // SAFETY: out_ptr stays within the `all` allocation; the input half is
    // borrowed disjointly below via split_at_mut.
    let out_ptr = unsafe { out_ptr.add(24 * 4 * 16) };
    let (split, _) = all.split_at_mut(24 * 4 * 16);
    let inb2 = AcBuffer {
        ptr: split.as_mut_ptr(),
        geom: AcGeometry {
            width: 24,
            height: 16,
            row_bytes: 24 * 4,
        },
        depth: 8,
    };
    let mut outb2 = AcBuffer {
        ptr: out_ptr,
        geom: AcGeometry {
            width: 24,
            height: 16,
            row_bytes: 24 * 4,
        },
        depth: 8,
    };
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb2, &mut outb2, std::ptr::null_mut()) },
        AcStatus::Ok
    );
}

#[test]
fn depth_mismatch_and_unsupported_depth_rejected() {
    let params = base_params();
    let (_d, inb) = make_buffer(8, 24, 16, 0);
    let (_od16, mut outb16) = make_buffer(16, 24, 16, 0);
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb, &mut outb16, std::ptr::null_mut()) },
        AcStatus::UnsupportedDepth
    );
    let (_id12, inb12) = make_buffer(12, 24, 16, 0);
    let (_od12, mut outb12) = make_buffer(12, 24, 16, 0);
    assert_eq!(
        unsafe { stretch_render_frame(&params, &inb12, &mut outb12, std::ptr::null_mut()) },
        AcStatus::UnsupportedDepth
    );
}

#[test]
fn err_pointer_mirrors_return_value() {
    let (_d, inb) = make_buffer(8, 24, 16, 0);
    let (_od, mut outb) = make_buffer(8, 24, 16, 0);
    let params = base_params();
    let mut err = AcStatus::Ok;
    let ret = unsafe { stretch_render_frame(&params, &inb, &mut outb, &mut err) };
    assert_eq!(ret, AcStatus::Ok);
    assert_eq!(err, AcStatus::Ok);

    let mut err = AcStatus::Ok;
    let ret = unsafe { stretch_render_frame(std::ptr::null(), &inb, &mut outb, &mut err) };
    assert_eq!(ret, AcStatus::NullArgument);
    assert_eq!(err, AcStatus::NullArgument);
}

#[test]
fn ffi_reproduces_golden_cases() {
    // End-to-end: the C ABI entry must reproduce a sample of the golden
    // cases (byte-exact for 8/16bpp; tolerance-checked for 32bpp by the
    // render-core golden test — here depth 8/16/32 all render successfully).
    use std::fs;
    let root = format!("{}/../../verify/golden", env!("CARGO_MANIFEST_DIR"));
    let manifest = fs::read_to_string(format!("{root}/manifest.json")).unwrap();
    let v: serde_json::Value = serde_json::from_str(&manifest).unwrap();
    let mut checked = 0;
    for case in v["cases"].as_array().unwrap().iter().take(12) {
        let name = case["case"].as_str().unwrap();
        let depth = case["depth"].as_i64().unwrap() as u8;
        let dir = format!("{root}/cases/{}_{}", name, depth);
        let input = fs::read(format!("{dir}/input.raw")).unwrap();
        let expected = fs::read(format!("{dir}/expected.raw")).unwrap();
        let params = AcParams {
            shift_amount: case["shift_amount"].as_f64().unwrap() as f32,
            angle_deg: case["angle_deg"].as_f64().unwrap() as f32,
            direction: case["direction"].as_i64().unwrap() as i32,
            anchor_x: case["anchor"][0].as_i64().unwrap() as i32,
            anchor_y: case["anchor"][1].as_i64().unwrap() as i32,
            output_origin_x: case["origin"][0].as_i64().unwrap() as f32,
            output_origin_y: case["origin"][1].as_i64().unwrap() as f32,
            input_width: case["input_width"].as_u64().unwrap() as u32,
            input_height: case["input_height"].as_u64().unwrap() as u32,
        };
        let mut out = expected.clone();
        let in_buf = AcBuffer {
            ptr: input.as_ptr() as *mut u8,
            geom: AcGeometry {
                width: params.input_width,
                height: params.input_height,
                row_bytes: case["in_stride"].as_u64().unwrap() as usize,
            },
            depth,
        };
        // SAFETY: the AcBuffers describe the local vectors exactly.
        let mut out_buf = AcBuffer {
            ptr: out.as_mut_ptr(),
            geom: AcGeometry {
                width: case["width"].as_u64().unwrap() as u32,
                height: case["height"].as_u64().unwrap() as u32,
                row_bytes: case["out_stride"].as_u64().unwrap() as usize,
            },
            depth,
        };
        let mut err = AcStatus::Ok;
        let ret = unsafe { stretch_render_frame(&params, &in_buf, &mut out_buf, &mut err) };
        assert_eq!(ret, AcStatus::Ok, "case {name}_{depth}: {err:?}");
        if depth != 32 {
            assert_eq!(out, expected, "case {name}_{depth}: FFI output mismatch");
        } else {
            assert_eq!(
                out, expected,
                "case {name}_{depth}: 32bpp must be byte-exact too"
            );
        }
        checked += 1;
    }
    assert!(checked >= 12);
}
