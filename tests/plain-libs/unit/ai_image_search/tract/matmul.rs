use super::*;
use crate::binary16::from_f32;

thread_local! {
    pub(super) static TILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(in crate::ai_image_search::tract) static HALF_PRODUCTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(in crate::ai_image_search::tract) static RHS_CONVERSIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn values(shape: &[usize], seed: usize) -> Array<u16> {
    let len = shape.iter().product();
    let data = (0..len)
        .map(|i| from_f32((((i * 71 + seed) % 193) as f32 - 96.0) / 73.0))
        .collect();
    super::super::tensor::array(shape, data).unwrap()
}

fn compare(a: &[usize], b: &[usize], at: bool, bt: bool, shape: &[usize]) {
    let a = values(a, 7);
    let b = values(b, 61);
    let expected = product(&a.mapv(to_f32), &b.mapv(to_f32), at, bt, -0.6875)
        .unwrap()
        .mapv(from_f32);
    let Tensor::F16(actual) = matmul(&Tensor::F16(a), &Tensor::F16(b), at, bt, -0.6875).unwrap()
    else {
        panic!("expected half precision");
    };
    assert_eq!(actual.shape(), shape);
    assert_eq!(actual, expected);
}

#[test]
fn half_products_match_single_precision_accumulation() {
    for at in [false, true] {
        for bt in [false, true] {
            let a = if at { [2, 1, 259, 9] } else { [2, 1, 9, 259] };
            let b = if bt {
                [1, 3, 137, 259]
            } else {
                [1, 3, 259, 137]
            };
            compare(&a, &b, at, bt, &[2, 3, 9, 137]);
        }
    }
    compare(&[5], &[5], false, false, &[]);
    compare(&[5], &[2, 5, 131], true, false, &[2, 131]);
    compare(&[3, 5], &[5], false, true, &[3]);
    compare(&[2, 0], &[0, 19], false, false, &[2, 19]);
    compare(&[0, 4], &[4, 7], false, false, &[0, 7]);
    compare(&[2, 4], &[4, 0], false, false, &[2, 0]);
}

#[test]
fn onnx_matmul_broadcasts_and_gemm_transposes_before_adding_bias() {
    use super::super::ops::Op;

    fn half(shape: &[usize], data: &[i16]) -> Tensor {
        let data = data.iter().map(|&x| from_f32(f32::from(x))).collect();
        Tensor::F16(super::super::tensor::array(shape, data).unwrap())
    }

    let a = half(&[2, 1, 1, 2], &[1, 2, 3, 4]);
    let b = half(&[1, 3, 2, 1], &[1, 0, 0, 1, -2, 3]);
    let outputs = Op::MatMul.eval(&[Some(&a), Some(&b)], 1).unwrap();
    let [Tensor::F16(result)] = outputs.as_slice() else {
        panic!("expected one half tensor")
    };
    let Tensor::F16(expected) = half(&[2, 3, 1, 1], &[1, 2, 4, 3, 4, 6]) else {
        unreachable!()
    };
    assert_eq!(*result, expected);

    let a = half(&[3, 2], &[1, 4, 2, 5, 3, 6]);
    let b = half(&[2, 3], &[2, 0, -2, 0, 2, 0]);
    let bias = half(&[2], &[1, -1]);
    let gemm = Op::Gemm {
        trans_a: true,
        trans_b: true,
        alpha: 0.5,
        beta: 2.0,
    };
    let outputs = gemm.eval(&[Some(&a), Some(&b), Some(&bias)], 1).unwrap();
    let [Tensor::F16(result)] = outputs.as_slice() else {
        panic!("expected one half tensor")
    };
    let Tensor::F16(expected) = half(&[2, 2], &[0, 0, 0, 3]) else {
        unreachable!()
    };
    assert_eq!(*result, expected);
}

#[test]
fn half_products_reject_invalid_shapes() {
    for (a, b) in [
        (vec![], vec![1]),
        (vec![2, 3], vec![4, 2]),
        (vec![2, 1, 4], vec![3, 4, 1]),
    ] {
        assert!(
            matmul(
                &Tensor::F16(values(&a, 0)),
                &Tensor::F16(values(&b, 0)),
                false,
                false,
                1.0
            )
            .is_err()
        );
    }
}

#[test]
fn packed_projection_and_dynamic_tails_match_independent_dot_products() {
    for k in [1, 255, 256, 259, 768] {
        let (m, n) = (9, 17);
        let a = values(&[3, 3, k], 17);
        let b = values(&[k, n], 31);
        let projection = Projection::new(&b).unwrap();
        TILES.set(0);
        let Tensor::F16(cached) = projection.apply(&a, 1).unwrap() else {
            panic!()
        };
        assert_eq!(cached.shape(), [3, 3, n]);
        assert_eq!(TILES.get(), 2 * 2 * k.div_ceil(256));
        let dynamic = product(&a.mapv(to_f32), &b.mapv(to_f32), false, false, 1.).unwrap();
        let left = a.as_slice().unwrap();
        let right = b.as_slice().unwrap();
        for i in 0..m {
            for j in 0..n {
                let mut expected = 0f32;
                for start in (0..k).step_by(256) {
                    let mut part = 0f32;
                    for r in start..k.min(start + 256) {
                        let x = to_f32(left[i * k + r]);
                        let y = to_f32(right[r * n + j]);
                        part = if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
                            x.mul_add(y, part)
                        } else {
                            x * y + part
                        };
                    }
                    expected += part;
                }
                assert_eq!(
                    dynamic.as_slice().unwrap()[i * n + j].to_bits(),
                    expected.to_bits()
                );
                assert_eq!(cached.as_slice().unwrap()[i * n + j], from_f32(expected));
            }
        }
        assert!(projection.apply(&values(&[k + 1], 0), 1).is_err());
    }
}

#[test]
fn vector_and_transposed_products_validate_shapes_across_types() {
    macro_rules! check {
        ($kind:ident,$ty:ty) => {{
            let a = Tensor::$kind(
                array(
                    &[2, 3],
                    vec![1, 2, 3, 4, 5, 6]
                        .into_iter()
                        .map(|n| n as $ty)
                        .collect(),
                )
                .unwrap(),
            );
            let b = Tensor::$kind(array(&[2], vec![2 as $ty, 3 as $ty]).unwrap());
            let Tensor::$kind(result) = matmul(&a, &b, true, false, 2.).unwrap() else {
                panic!()
            };
            assert_eq!(result.shape(), [3]);
            assert_eq!(result.into_vec(), [28 as $ty, 38 as $ty, 48 as $ty]);
            assert!(matmul(&a, &b, false, false, 1.).is_err());
        }};
    }
    check!(I32, i32);
    check!(I64, i64);
    check!(U32, u32);
    check!(U64, u64);
    check!(F32, f32);
    check!(F64, f64);
}

#[test]
fn projection_reads_non_contiguous_rows_in_logical_order() {
    let a = values(&[17, 9], 13).permute(&[1, 0]);
    let b = values(&[17, 12], 29);
    let expected = product(&a.mapv(to_f32), &b.mapv(to_f32), false, false, 1.).unwrap();
    let Tensor::F16(actual) = Projection::new(&b).unwrap().apply(&a, 1).unwrap() else {
        panic!("expected half precision")
    };
    assert_eq!(actual, expected.mapv(from_f32));
}

#[test]
fn projection_packs_full_panels_and_pads_only_the_tail() {
    let weights = values(&[257, 17], 31);
    let packed = Projection::new(&weights).unwrap();
    assert_eq!(packed.blocks.len(), 257 * 2);
    for (index, row) in packed.blocks.iter().enumerate() {
        let (k, start) = match index {
            0..256 => (index, 0),
            256..512 => (index - 256, 12),
            _ => (256, (index - 512) * 12),
        };
        for (j, value) in row.iter().enumerate() {
            let expected = if start + j < 17 {
                to_f32(*weights.at(&[k, start + j]))
            } else {
                0.0
            };
            assert_eq!(value.to_bits(), expected.to_bits());
        }
    }
}

#[test]
fn parallel_projection_preserves_partial_tiles_and_depth_rounding() {
    let (k, n) = (257, 259);
    let projection = Projection::new(&values(&[k, n], 13)).unwrap();
    for (m, caller_rows) in [(0, 0usize), (64, 64), (129, 72)] {
        let input = values(&[m, k], 31);
        TILES.set(0);
        let Tensor::F16(serial) = projection.apply(&input, 1).unwrap() else {
            panic!()
        };
        let tiles_per_strip = n.div_ceil(COLS) * k.div_ceil(DEPTH);
        assert_eq!(TILES.get(), m.div_ceil(ROWS) * tiles_per_strip);
        TILES.set(0);
        let Tensor::F16(parallel) = projection.apply(&input, 8).unwrap() else {
            panic!()
        };
        // The thread-local counter sees only the caller's share of the rows.
        assert_eq!(TILES.get(), caller_rows.div_ceil(ROWS) * tiles_per_strip);
        assert_eq!(parallel, serial);
    }
}
