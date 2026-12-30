use super::*;

#[test]
fn tensor_type_merges_repeated_messages_and_rejects_truncated_shapes() {
    let wire = [0x0a, 2, 0x08, 7, 0x0a, 2, 0x12, 0];
    let ty: proto::TypeProto = wire::decode(&Bytes::copy_from_slice(&wire)).unwrap();
    let tensor = ty.value.unwrap();
    assert_eq!(tensor.elem_type, 7);
    assert!(tensor.shape.unwrap().dim.is_empty());
    assert!(wire::decode::<proto::TypeProto>(&Bytes::copy_from_slice(&wire[..7])).is_err());
}

fn int<'a>(name: &'a str, shape: &'a [i64]) -> Input<'a> {
    Input {
        name,
        shape,
        values: Values::Integer(Vec::new()),
    }
}

#[test]
fn resolves_manifest_inputs_and_output_in_graph_order() {
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("encoder.onnx");
    std::fs::write(
        &path,
        include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../plain-rs/testdata/image_search/named_text.onnx"
        )),
    )
    .unwrap();
    let graph = read(&path).unwrap().graph.unwrap();
    let inputs = [
        int("tokens", &[1, 6]),
        int("segments", &[1, 6]),
        int("attention", &[1, 6]),
    ];
    let bindings = graph.bind(&inputs, "embedding").unwrap();
    assert_eq!(bindings.input_order, [1, 2, 0]);
    assert_eq!(bindings.output, 1);
    assert!(graph.bind(&inputs, "missing").is_err());
    assert!(graph.bind(&inputs[..2], "embedding").is_err());
    assert!(
        graph
            .bind(
                &[
                    int("tokens", &[1, 5]),
                    int("segments", &[1, 6]),
                    int("attention", &[1, 6])
                ],
                "embedding"
            )
            .is_err()
    );
}

#[test]
#[ignore = "requires the original SigLIP2 files in PLAIN_TEST_SIGLIP2_PACKAGE"]
fn resolves_all_siglip2_input_symbols_from_actual_shapes() {
    let dir = std::path::PathBuf::from(std::env::var_os("PLAIN_TEST_SIGLIP2_PACKAGE").unwrap());
    for (file, input, expected) in [
        (
            "image.onnx",
            Input {
                name: "pixel_values",
                shape: &[1, 3, 256, 256],
                values: Values::Float(Vec::new()),
            },
            vec![
                ("batch_size", 1),
                ("num_channels", 3),
                ("height", 256),
                ("width", 256),
            ],
        ),
        (
            "text.onnx",
            int("input_ids", &[1, 64]),
            vec![("batch_size", 1), ("sequence_length", 64)],
        ),
    ] {
        let graph = read(&dir.join(file)).unwrap().graph.unwrap();
        let binding = graph.bind(&[input], "pooler_output").unwrap();
        assert_eq!(binding.output, 1);
        assert_eq!(binding.input_order, [0]);
        assert_eq!(
            binding.symbols,
            expected
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect()
        );
    }
}

#[test]
fn tensor_fields_preserve_order_bits_and_weight_storage() {
    let source = Bytes::from(vec![
        8, 2, 10, 3, 3, 128, 1, 8, 4, 37, 0, 0, 0, 128, 34, 4, 0, 0, 128, 63, 40, 1, 42, 1, 2, 50,
        1, 255, 56, 7, 58, 1, 8, 81, 0, 0, 0, 0, 0, 0, 240, 63, 82, 8, 0, 0, 0, 0, 0, 0, 0, 128,
        88, 9, 90, 1, 10, 74, 4, 1, 2, 3, 4,
    ]);
    let t: proto::TensorProto = wire::decode(&source).unwrap();
    assert_eq!(t.dims, [2, 3, 128, 4]);
    assert_eq!(
        t.float_data.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        [0x80000000, 1f32.to_bits()]
    );
    assert_eq!(t.double_data[0], 1.);
    assert_eq!(t.double_data[1].to_bits(), (-0f64).to_bits());
    assert_eq!(t.int32_data, [1, 2]);
    assert_eq!(t.int64_data, [7, 8]);
    assert_eq!(t.uint64_data, [9, 10]);
    assert_eq!(t.string_data, [vec![255]]);
    assert_eq!(t.raw_data.as_ptr(), source[source.len() - 4..].as_ptr());
    drop(source);
    assert_eq!(t.raw_data.as_ref(), [1, 2, 3, 4]);
}

#[test]
fn dimensions_keep_the_last_choice_and_unknown_fields_are_skipped() {
    let input = Bytes::from_static(&[8, 3, 27, 32, 1, 28, 18, 1, b'n']);
    let dim: proto::tensor_shape_proto::Dimension = wire::decode(&input).unwrap();
    assert!(matches!(dim.value, Some(dimension::Value::DimParam(s)) if s == "n"));
    let mut groups = vec![27; 100];
    groups.extend([28; 100]);
    assert!(wire::decode::<proto::TypeProto>(&Bytes::copy_from_slice(&groups)).is_ok());
    groups.insert(0, 27);
    groups.push(28);
    assert!(wire::decode::<proto::TypeProto>(&Bytes::from(groups)).is_err());
}

#[test]
fn rejects_bad_keys_lengths_wire_types_and_incomplete_packed_values() {
    for bytes in [
        &[0][..],
        &[14],
        &[8, 128],
        &[27, 36],
        &[28],
        &[0xff; 10],
        &[128, 128, 128, 128, 16],
        &[66, 1, 255],
        &[66, 3, 65],
        &[10, 1, 128],
        &[34, 3, 0, 0, 0],
        &[82, 1, 0],
        &[13, 0, 0, 0, 0],
        &[74, 255, 255, 255, 255, 255, 255, 255, 255, 255, 1],
    ] {
        assert!(
            wire::decode::<proto::TensorProto>(&Bytes::copy_from_slice(bytes)).is_err(),
            "{bytes:?}"
        );
    }
}

#[test]
fn file_decoder_reports_the_invalid_nested_field() {
    let dir = crate::temporary::tempdir().unwrap();
    let path = dir.path().join("invalid.onnx");
    std::fs::write(&path, [58, 5, 10, 3, 34, 1, 255]).unwrap();
    let error = read(&path).unwrap_err();
    assert!(error.contains("NodeProto.op_type"));
    assert!(error.contains("UTF-8"));
}
