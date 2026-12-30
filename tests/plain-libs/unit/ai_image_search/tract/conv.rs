use super::super::{
    onnx::proto::{AttributeProto, attribute_proto::AttributeType},
    tensor::array,
};
use super::*;

#[test]
fn grouped_convolution_preserves_channels_bias_and_partial_output_blocks() {
    let conv = Conv::parse(&NodeProto {
        op_type: "Conv".into(),
        attribute: vec![AttributeProto {
            name: "group".into(),
            r#type: AttributeType::Int as i32,
            i: 2,
            ..Default::default()
        }],
        ..Default::default()
    })
    .unwrap();
    let input = Tensor::F32(array(&[1, 2, 131], (0..262).map(|i| i as f32).collect()).unwrap());
    let kernel = Tensor::F32(array(&[2, 1, 2], vec![2., 1., 1., -1.]).unwrap());
    let bias = Tensor::F32(array(&[2], vec![-1., 4.]).unwrap());
    let Tensor::F32(result) = conv.eval(&input, &kernel, Some(&bias)).unwrap() else {
        panic!()
    };
    assert_eq!(result.shape(), [1, 2, 130]);
    let output = result.into_vec();
    for i in 0..130 {
        assert_eq!(output[i], (3 * i) as f32);
        assert_eq!(output[i + 130], 3.);
    }
    let invalid = Tensor::F32(array(&[1], vec![0.]).unwrap());
    assert!(conv.eval(&input, &kernel, Some(&invalid)).is_err());
}
