//! Concurrency tests (SUPERVISION.md §5): the core holds no global mutable
//! state; rendering the same input concurrently from many threads must
//! produce identical outputs, including across depths and directions.

use std::sync::Arc;

use render_core::{render, Depth, Direction, RenderParams};

fn make_input(w: usize, h: usize, depth: Depth) -> (Vec<u8>, usize) {
    let px = depth.pixel_bytes();
    let stride = w * px + 4;
    let mut buf = vec![0u8; stride * h];
    let mut v = 0x1Fu32;
    for y in 0..h {
        for x in 0..w {
            v = v.wrapping_mul(1103515245).wrapping_add(12345);
            let a = if (x + y) % 4 == 0 { 0 } else { 200 };
            let r = (v >> 8) as u8;
            let g = (v >> 16) as u8;
            let b = (v >> 24) as u8;
            let off = y * stride + x * px;
            match depth {
                Depth::Bits8 => buf[off..off + 4].copy_from_slice(&[a, r, g, b]),
                Depth::Bits16 => {
                    for (i, c) in [a, r, g, b].iter().enumerate() {
                        let q = ((*c as u32) * 128) as u16;
                        buf[off + 2 * i..off + 2 * i + 2].copy_from_slice(&q.to_ne_bytes());
                    }
                }
                Depth::Bits32 => {
                    for (i, c) in [a, r, g, b].iter().enumerate() {
                        let f = *c as f32 / 255.0;
                        buf[off + 4 * i..off + 4 * i + 4].copy_from_slice(&f.to_ne_bytes());
                    }
                }
            }
        }
    }
    (buf, stride)
}

fn params_for(direction: Direction) -> RenderParams {
    RenderParams {
        shift_amount: 17.0,
        angle_deg: 38.0,
        direction,
        anchor_x: 12.0,
        anchor_y: 9.0,
        output_origin_x: 6.0,
        output_origin_y: 6.0,
        width: 36,
        height: 30,
        input_width: 24,
        input_height: 18,
    }
}

#[test]
fn concurrent_identical_renders_match() {
    const THREADS: usize = 8;
    for depth in [Depth::Bits8, Depth::Bits16, Depth::Bits32] {
        for direction in [Direction::Both, Direction::Forward, Direction::Backward] {
            let (input, in_stride) = make_input(24, 18, depth);
            let out_px = 36 * depth.pixel_bytes();
            let input = Arc::new(input);
            let params = Arc::new(params_for(direction));
            let mut outputs: Vec<Vec<u8>> = Vec::with_capacity(THREADS);
            let mut handles = Vec::with_capacity(THREADS);
            for _ in 0..THREADS {
                let input = Arc::clone(&input);
                let params = Arc::clone(&params);
                handles.push(std::thread::spawn(move || {
                    let mut out = vec![0u8; out_px * 30];
                    render(&params, depth, &input, in_stride, &mut out, out_px).unwrap();
                    out
                }));
            }
            for h in handles {
                outputs.push(h.join().unwrap());
            }
            for out in &outputs[1..] {
                assert_eq!(
                    out, &outputs[0],
                    "depth {depth:?} dir {direction:?} diverged"
                );
            }
        }
    }
}

#[test]
fn concurrent_mixed_depths_and_directions() {
    // Hammer the FFI-adjacent entry from many threads with varying inputs;
    // every render must equal the single-threaded result of its own case.
    let cases: Vec<(Depth, Direction)> = [Depth::Bits8, Depth::Bits16, Depth::Bits32]
        .iter()
        .flat_map(|d| {
            [Direction::Both, Direction::Forward, Direction::Backward].map(|dir| (*d, dir))
        })
        .collect();

    let expected: Vec<Vec<u8>> = cases
        .iter()
        .map(|(depth, dir)| {
            let (input, in_stride) = make_input(24, 18, *depth);
            let out_px = 36 * depth.pixel_bytes();
            let mut out = vec![0u8; out_px * 30];
            render(
                &params_for(*dir),
                *depth,
                &input,
                in_stride,
                &mut out,
                out_px,
            )
            .unwrap();
            out
        })
        .collect();

    let shared: Vec<_> = cases
        .iter()
        .map(|(depth, dir)| {
            let (input, in_stride) = make_input(24, 18, *depth);
            (input, in_stride, *depth, *dir)
        })
        .collect();

    let mut handles = Vec::new();
    for round in 0..4 {
        for (i, (input, in_stride, depth, dir)) in shared.iter().enumerate() {
            let input = input.clone();
            let in_stride = *in_stride;
            let depth = *depth;
            let dir = *dir;
            let expected = expected[i].clone();
            let out_px = depth.pixel_bytes() * 36;
            handles.push(std::thread::spawn(move || {
                let mut out = vec![0u8; out_px * 30];
                render(&params_for(dir), depth, &input, in_stride, &mut out, out_px).unwrap();
                assert_eq!(out, expected, "round {round} case {i} diverged");
            }));
        }
    }
    for h in handles {
        h.join().unwrap();
    }
}
