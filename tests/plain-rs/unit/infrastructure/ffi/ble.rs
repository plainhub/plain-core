use super::*;

#[test]
fn nearby_body_roundtrips_through_the_native_codec() {
    let body = (0..64).map(|value| value as u8).collect::<Vec<_>>();
    let message = call(0, &body).unwrap().unwrap();
    assert_eq!(call(1, &message).unwrap().unwrap(), body);
}

#[test]
fn c_buffer_reports_error_and_is_released() {
    let buffer = unsafe { plain_ble_call(99, std::ptr::null(), 0) };
    assert_eq!(buffer.status, -1);
    assert!(buffer.len > 0);
    unsafe {
        plain_ble_buffer_free(buffer);
    }
}

#[test]
fn removed_actions_cannot_be_called_through_native_codecs() {
    for action in [2, 3, 4, 5, 6, 7, 8, 11, 12] {
        assert_eq!(call(action, &[]).unwrap_err(), "Invalid BLE codec action",);
        let buffer = unsafe { plain_ble_call(action, std::ptr::null(), 0) };
        assert_eq!(buffer.status, -1);
        unsafe { plain_ble_buffer_free(buffer) };
    }
}

#[test]
fn discovery_codec_filters_service_uuids_without_service_data() {
    let id = "706c6169-2d74-8e53-9a16-f08b62c591d3";
    let input =
        plain_libs::serde_json::to_vec(&vec!["180D".to_string(), id.to_uppercase()]).unwrap();
    let decoded = call(9, &input).unwrap().unwrap();
    assert_eq!(
        plain_libs::serde_json::from_slice::<String>(&decoded).unwrap(),
        id
    );
    assert_eq!(call(9, br#"["180D"]"#).unwrap().unwrap(), b"null");
    assert!(call(9, &[0; 1651]).is_err());
    assert!(call(9, b"invalid").is_err());
}

#[test]
fn native_stream_returns_both_messages_from_one_read() {
    let handle = plain_ble_new(true);
    let input = [vec![1], vec![10; 130]].concat();
    let first = call(10, &input).unwrap().unwrap();
    let second = call(10, &[1, 30]).unwrap().unwrap();
    assert_eq!(&first[..3], &[1, 0x82, 1]);
    assert_eq!(fragment(5, handle, &first[..2]).unwrap(), None);
    let tail = [first[2..].to_vec(), second].concat();
    assert_eq!(fragment(5, handle, &tail).unwrap().unwrap(), input);
    assert_eq!(fragment(5, handle, &[]).unwrap().unwrap(), [1, 30]);
    assert_eq!(fragment(5, handle, &[]).unwrap(), None);
    plain_ble_free(handle);
    assert!(fragment(5, handle, &tail).is_err());
}

#[test]
fn native_gatt_keeps_the_existing_header_and_round_trips_at_mtu_20() {
    let body: Vec<u8> = (0..8192).map(|byte| byte as u8).collect();
    let message = call(0, &body).unwrap().unwrap();
    let out = encoder(255, 20, &message).unwrap();
    let incoming = plain_ble_new(false);
    let mut complete = None;
    for sequence in 0.. {
        let Some(frame) = fragment(4, out, &[]).unwrap() else {
            break;
        };
        assert!(frame.len() <= 20);
        if sequence == 128 {
            assert_eq!(&frame[..4], &[0x20, 255, 0x80, 1]);
        }
        complete = fragment(3, incoming, &frame).unwrap().or(complete);
    }
    assert_eq!(plain_ble_info(incoming), 255);
    assert_eq!(call(1, &complete.unwrap()).unwrap().unwrap(), body);
    plain_ble_free(out);
    plain_ble_free(incoming);
    assert!(fragment(4, out, &[]).is_err());
    assert!(fragment(3, incoming, &[]).is_err());
}

#[test]
fn native_duplex_stream_routes_simultaneous_exchanges_and_drops_late_replies() {
    let a = plain_ble_new(true);
    let b = plain_ble_new(true);
    let request = |id: &str| {
        ble_wire::HttpRequest::new("POST", "/peer_graphql", vec![1, 2, 3])
            .header("c-id", id)
            .encode()
            .unwrap()
    };
    fragment(9, a, b"b").unwrap();
    fragment(9, b, b"a").unwrap();
    let ra = fragment(6, a, &request("a")).unwrap().unwrap();
    let rb = fragment(6, b, &request("b")).unwrap().unwrap();
    let ab = fragment(5, b, &ra[4..]).unwrap().unwrap();
    let ba = fragment(5, a, &rb[4..]).unwrap().unwrap();
    assert_eq!(&ab[..6], &[ble_wire::DUPLEX_MARKER, 0, 1, 0, 0, 0]);
    assert_eq!(&ba[..6], &[ble_wire::DUPLEX_MARKER, 0, 1, 0, 0, 0]);
    assert_eq!(fragment(5, a, &rb[4..]).unwrap(), None);
    fragment(10, a, b"b").unwrap();
    fragment(10, b, b"a").unwrap();
    assert_eq!(fragment(11, a, &[]).unwrap().unwrap(), b"b");
    let response = |handle, input: &[u8], payload: &[u8]| {
        fragment(7, handle, &[&input[2..6], payload].concat()).unwrap().unwrap()
    };
    let to_a = response(b, &ab, b"response A");
    let to_b = response(a, &ba, b"response B");
    assert_eq!(fragment(5, a, &to_a).unwrap().unwrap()[6..], *b"response A");
    fragment(8, b, &rb[..4]).unwrap();
    assert_eq!(fragment(5, b, &to_b).unwrap(), None);
    assert_eq!(fragment(13, a, &[]).unwrap().unwrap(), vec![1]);
    assert_eq!(fragment(13, b, &[]).unwrap().unwrap(), vec![1]);
    plain_ble_free(a);
    plain_ble_free(b);
}
