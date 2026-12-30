use super::super::{model::Model, tensor::Tensor};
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
        let output = op.eval(&[Some(&input)]).unwrap();
        let [Tensor::F16(values)] = output.as_slice() else {
            panic!("expected a half tensor")
        };
        assert_eq!(values.shape(), [256, 256]);
        assert_eq!(values.as_slice().unwrap(), expected);
    }
    assert_eq!(TANH_CALLS.get(), 0);
}
