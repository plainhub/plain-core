use super::*;

thread_local! {
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    pub(super) static NEON_TILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
    let outputs = Op::MatMul.eval(&[Some(&a), Some(&b)]).unwrap();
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
    let outputs = gemm.eval(&[Some(&a), Some(&b), Some(&bias)]).unwrap();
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
        #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
        NEON_TILES.set(0);
        let Tensor::F16(cached) = projection.apply(&a).unwrap() else {
            panic!()
        };
        assert_eq!(cached.shape(), [3, 3, n]);
        #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
        assert_eq!(NEON_TILES.get(), 2 * 3 * k.div_ceil(256));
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
        assert!(projection.apply(&values(&[k + 1], 0)).is_err());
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
fn projection_conversions_preserve_half_bits_and_rounding_boundaries() {
    let mut bits: Vec<_> = (0..=u16::MAX).collect();
    bits.extend([1, 0x8000, 0x7c01]);
    let values = widen(&array(&[bits.len()], bits.clone()).unwrap());
    for (&v, &x) in values.iter().zip(&bits) {
        assert_eq!(v.to_bits(), to_f32(x).to_bits());
    }
    let mut inputs = values;
    for x in 0..0x7bff {
        let tie = (to_f32(x) + to_f32(x + 1)) * 0.5;
        for v in [tie.next_down(), tie, tie.next_up()] {
            inputs.extend([v, -v]);
        }
    }
    inputs.extend([65519., 65520., -65520., f32::from_bits(0x7f800001)]);
    let result = narrow(&inputs);
    assert_eq!(result.len(), inputs.len());
    for (&v, &x) in result.iter().zip(&inputs) {
        assert_eq!(v, from_f32(x), "{x:?}");
    }
}

#[test]
fn projection_reads_non_contiguous_rows_in_logical_order() {
    let a = values(&[17, 9], 13).permute(&[1, 0]);
    let b = values(&[17, 12], 29);
    let expected = product(&a.mapv(to_f32), &b.mapv(to_f32), false, false, 1.).unwrap();
    let Tensor::F16(actual) = Projection::new(&b).unwrap().apply(&a).unwrap() else {
        panic!("expected half precision")
    };
    assert_eq!(actual, expected.mapv(from_f32));
}

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
#[test]
fn neon_projection_preserves_each_accumulator_before_rounding() {
    let rows = |seed| {
        values(&[256, 8], seed)
            .into_vec()
            .as_chunks::<8>()
            .0
            .iter()
            .map(|row| row.map(to_f32))
            .collect::<Vec<_>>()
    };
    let (a, b) = (rows(11), rows(31));
    for k in [1, 7, 255, 256] {
        let expected = tile(&a[..k], &b[..k]);
        let actual = projection_tile(&a[..k], &b[..k]);
        assert_eq!(
            actual.map(|r| r.map(f32::to_bits)),
            expected.map(|r| r.map(f32::to_bits))
        );
    }
}
