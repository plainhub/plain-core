use super::super::{
    model::Model,
    tensor::{Array, Tensor, array},
};
use super::Binary;
use crate::ai_image_search::{Input, Values};

#[test]
fn custom_graphs_execute_named_math_and_activation_outputs() {
    let directory = crate::temporary::tempdir().unwrap();
    let path = directory.path().join("activation.onnx");
    for (op, x, y) in [
        ("Acos", 0.5, 1.0471976),
        ("Asin", 0.5, 0.5235988),
        ("Atan", 1., 0.7853982),
        ("Acosh", 2., 1.316958),
        ("Asinh", -2., -1.4436355),
        ("Atanh", 0.5, 0.54930615),
        ("Cosh", -1., 1.5430807),
        ("Sinh", -1., -1.1752012),
        ("Tan", 0.5, 0.5463025),
        ("Round", 2.5, 2.),
        ("Round", -3.5, -4.),
        ("Round", -0.5, -0.),
        ("Sign", -0.25, -1.),
        ("Erf", -0.5, -0.5204999),
        ("Erf", 2., 0.9953223),
        ("Elu", -1., -0.63212055),
        ("Celu", -1., -0.63212055),
        ("LeakyRelu", -1., -0.01),
        ("ThresholdedRelu", 1., 0.),
        ("HardSigmoid", -1., 0.3),
        ("HardSwish", -1., -0.33333334),
        ("Softplus", 100., 100.),
        ("Softsign", -3., -0.75),
        ("Mish", -1., -0.30340147),
        ("Selu", -1., -1.1113307),
        ("Gelu", -1., -0.15865526),
    ] {
        // A single node with float input and output, IR 10 and opset 20.
        let mut node = b"\x0a\x07samples\x12\x07encoded\x22".to_vec();
        node.push(op.len() as u8);
        node.extend_from_slice(op.as_bytes());
        let mut graph = vec![0x0a, node.len() as u8];
        graph.extend(node);
        graph.extend_from_slice(b"\x5a\x0f\x0a\x07samples\x12\x04\x0a\x02\x08\x01");
        graph.extend_from_slice(b"\x62\x0f\x0a\x07encoded\x12\x04\x0a\x02\x08\x01");
        let mut model = vec![8, 10, 0x42, 2, 0x10, 20, 0x3a, graph.len() as u8];
        model.extend(graph);
        std::fs::write(&path, model).unwrap();
        let mut inputs = [Input {
            name: "samples",
            shape: &[1],
            values: Values::Float(vec![x]),
        }];
        let Tensor::F32(out) = Model::open(&path, &inputs, "encoded")
            .unwrap()
            .run(&mut inputs)
            .unwrap()
        else {
            panic!("expected float output")
        };
        let actual = *out.at(&[0]);
        assert!(
            (actual - y).abs() < 2e-6,
            "{op}({x}) = {actual}, expected {y}"
        );
        if op == "Round" && x == -0.5 {
            assert!(actual.is_sign_negative());
        }
    }
}

thread_local! {
    pub(super) static TANH_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(super) static EXPONENTIALS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[test]
fn softmax_evaluates_each_exponential_once_in_axis_order() {
    let input =
        Tensor::F32(super::super::tensor::array(&[2, 2], vec![1000., -10., 999., -10.]).unwrap());
    for log in [true, false] {
        EXPONENTIALS.set(0);
        let Tensor::F32(output) = super::softmax(&input, 0, log).unwrap() else {
            panic!()
        };
        assert_eq!(EXPONENTIALS.get(), 4);
        let e = (-1.0_f32).exp();
        let sum = 1. + e;
        let expected = if log {
            [-sum.ln(), -2.0_f32.ln(), -1. - sum.ln(), -2.0_f32.ln()]
        } else {
            [1. / sum, 0.5, e / sum, 0.5]
        };
        assert_eq!(output.as_slice().unwrap(), expected);
    }
}

#[test]
fn half_tanh_reuses_exact_results_for_every_bit_pattern() {
    use super::super::{ops::Op, tensor::array};
    use crate::binary16::{from_f32, to_f32};

    let input = Tensor::F16(array(&[256, 256], (0..=u16::MAX).collect()).unwrap());
    let expected: Vec<_> = (0..=u16::MAX)
        .map(|bits| from_f32(to_f32(bits).tanh()))
        .collect();
    let op = Op::Unary(super::Unary::Tanh);
    for _ in 0..2 {
        TANH_CALLS.set(0);
        let output = op.eval(&[Some(&input)], 1).unwrap();
        let [Tensor::F16(values)] = output.as_slice() else {
            panic!("expected a half tensor")
        };
        assert_eq!(values.shape(), [256, 256]);
        assert_eq!(values.as_slice().unwrap(), expected);
    }
    assert_eq!(TANH_CALLS.get(), 0);
}

fn check_half_binary(op: Binary, lhs: &Array<u16>, rhs: &Array<u16>) {
    use crate::binary16::{from_f64, to_f32};
    let Tensor::F16(actual) = op
        .eval(&Tensor::F16(lhs.clone()), &Tensor::F16(rhs.clone()))
        .unwrap()
    else {
        panic!()
    };
    let shape = super::multi_broadcast(&[lhs.shape(), rhs.shape()]).unwrap();
    assert_eq!(actual.shape(), shape);
    let a = lhs.broadcast(&shape).unwrap();
    let b = rhs.broadcast(&shape).unwrap();
    let expected = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| from_f64(f64::from(op.float(to_f32(x), to_f32(y)))))
        .collect::<Vec<_>>();
    let actual = actual.into_vec();
    assert_eq!(actual.len(), expected.len());
    // Floating-point arithmetic does not guarantee the sign or payload of NaNs.
    for (index, (&actual, &expected)) in actual.iter().zip(&expected).enumerate() {
        assert!(
            actual == expected || (to_f32(actual).is_nan() && to_f32(expected).is_nan()),
            "half result at {index}: {actual:04x}, expected {expected:04x}"
        );
    }
}

#[test]
fn binary_reads_strided_and_broadcast_views_in_logical_order() {
    let a = array(&[12, 3], (0..36).map(|i| 0x3400 + i * 17).collect())
        .unwrap()
        .permute(&[1, 0]);
    let b = array(&[3, 1], vec![0x3c00, 0x8400, 0x7e01]).unwrap();
    for op in [Binary::Add, Binary::Sub, Binary::Mul] {
        check_half_binary(op, &a, &b);
    }
}

#[test]
fn binary_preserves_half_rounding_and_special_values_across_vector_boundaries() {
    let edges = [
        0x0000, 0x8000, 0x0001, 0x83ff, 0x0400, 0x3c00, 0x1000, 0x7bff, 0xfbff, 0x0001, 0x0400,
        0x3555, 0x3c00, 0x7bff, 0x7c00, 0x7e11, 0xfc00, 0xfd01,
    ];
    for op in [
        Binary::Add,
        Binary::Sub,
        Binary::Mul,
        Binary::Div,
        Binary::Pow,
        Binary::Min,
        Binary::Max,
    ] {
        for rhs in edges {
            let a = array(&[edges.len()], edges.to_vec()).unwrap();
            let b = array(&[1], vec![rhs]).unwrap();
            check_half_binary(op, &a, &b);
        }
    }
}

#[test]
fn binary_preserves_half_outputs_with_broadcast_and_tails() {
    let a = array(
        &[2, 4099],
        (0u32..8198).map(|i| i.wrapping_mul(39157) as u16).collect(),
    )
    .unwrap();
    let b = array(
        &[2, 4099],
        (0u32..8198)
            .map(|i| i.wrapping_mul(18719).wrapping_add(13577) as u16)
            .collect(),
    )
    .unwrap();
    let bias = array(&[2, 1], vec![0x3555, 0x8001]).unwrap();
    for op in [Binary::Add, Binary::Sub, Binary::Mul] {
        for rhs in [&b, &bias] {
            check_half_binary(op, &a, rhs);
            check_half_binary(op, rhs, &a);
        }
    }
}

#[test]
fn softmax_preserves_half_rounding_for_partial_rows() {
    let input = Tensor::F16(array(&[3, 9], vec![0x3c00; 27]).unwrap());
    let Tensor::F16(output) = super::softmax(&input, 1, false).unwrap() else {
        panic!()
    };
    assert_eq!(
        output.as_slice().unwrap(),
        &[crate::binary16::from_f64(1.0 / 9.0); 27]
    );
}
