use super::*;
#[test]
fn encoder_retains_message_and_roundtrips_native_handle() {
    let body = (0..8192).map(|v| v as u8).collect::<Vec<_>>();
    let message = call(0, 0, 0, 0, 0, &body).unwrap().unwrap();
    let encode = encoder(17, 512, &message).unwrap();
    let assembly = plain_ble_new();
    let mut complete = None;
    while let Some(frame) = call(4, encode, 0, 0, 0, &[]).unwrap() {
        assert!(frame.len() <= 512);
        if let Some(data) = call(3, assembly, 0, 0, 0, &frame).unwrap() {
            complete = Some(data);
        }
    }
    assert_eq!(plain_ble_info(assembly), 17);
    assert_eq!(
        call(1, 0, 0, 0, 0, &complete.unwrap()).unwrap().unwrap(),
        body
    );
    plain_ble_free(encode);
    plain_ble_free(assembly);
    assert!(call(4, encode, 0, 0, 0, &[]).is_err());
    assert!(call(3, assembly, 0, 0, 0, &[]).is_err());
}
#[test]
fn c_buffer_reports_error_and_is_released() {
    let buffer = unsafe { plain_ble_call(99, 0, 0, 0, 0, std::ptr::null(), 0) };
    assert_eq!(buffer.status, -1);
    assert!(buffer.len > 0);
    unsafe {
        plain_ble_buffer_free(buffer);
    }
}

#[test]
fn removed_gateway_and_nearby_actions_cannot_be_called_through_native_codecs() {
    for action in [5, 6, 7, 8, 10, 11, 12] {
        for data in [
            &[][..],
            br#"{"clientId":"706c6169-89f1-81c6-8bc7-6b67c2ffa178","token":"key","body":"{}"}"#
                .as_slice(),
        ] {
            assert_eq!(
                call(action, 0, 0, 0, 0, data).unwrap_err(),
                "Invalid BLE codec action",
            );
            let buffer = unsafe { plain_ble_call(action, 0, 0, 0, 0, data.as_ptr(), data.len()) };
            assert_eq!(buffer.status, -1);
            unsafe { plain_ble_buffer_free(buffer) };
        }
    }
}

#[test]
fn discovery_codec_filters_service_uuids_without_service_data() {
    let id = "706c6169-2d74-8e53-9a16-f08b62c591d3";
    let input =
        plain_libs::serde_json::to_vec(&vec!["180D".to_string(), id.to_uppercase()]).unwrap();
    let decoded = call(9, 0, 0, 0, 0, &input).unwrap().unwrap();
    assert_eq!(
        plain_libs::serde_json::from_slice::<String>(&decoded).unwrap(),
        id
    );
    assert_eq!(
        call(9, 0, 0, 0, 0, br#"["180D"]"#).unwrap().unwrap(),
        b"null"
    );
    assert!(call(9, 0, 0, 0, 0, &[0; 1651]).is_err());
    assert!(call(9, 0, 0, 0, 0, b"invalid").is_err());
}

#[test]
fn native_wire_uses_one_byte_ids_and_changes_sequence_width_in_place() {
    let message = ble_wire::nearby_message(&[], &vec![0xA5; 2600]).unwrap();
    assert!(encoder(256, 20, &message).is_err());
    let handle = encoder(255, 20, &message).unwrap();
    let assembly = plain_ble_new();
    let mut complete = None;
    for sequence in 0.. {
        let Some(frame) = call(4, handle, 0, 0, 0, &[]).unwrap() else {
            break;
        };
        if sequence == 128 {
            assert_eq!(&frame[..4], &[0x20, 255, 0x80, 1]);
        }
        complete = call(3, assembly, 0, 0, 0, &frame).unwrap().or(complete);
    }
    assert_eq!(complete.unwrap(), message);
    assert_eq!(plain_ble_info(assembly), 255);
    plain_ble_free(handle);
    plain_ble_free(assembly);
}
