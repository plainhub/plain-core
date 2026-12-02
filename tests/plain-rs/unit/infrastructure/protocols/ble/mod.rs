use super::*;

#[test]
fn fixed_peer_wire_vector() {
    let request = Request::PeerGraphql {
        client_id: "706c6169-0001-8000-8000-000000000001".into(),
        channel_id: "".into(),
        body: vec![0, 255],
    };
    let data = request.encode().unwrap();
    assert_eq!(
        data,
        [
            vec![41, 2, 1, 36, 0],
            b"706c6169-0001-8000-8000-000000000001".to_vec(),
            vec![0, 0, 0, 255]
        ]
        .concat()
    );
    assert_eq!(Request::decode(&data).unwrap(), request);
    assert_eq!(
        frame(&data, 0x78, 0, 512).unwrap().unwrap(),
        [vec![0x13, 0x78, 0], data].concat()
    );
}
#[test]
fn assembler_roundtrips_all_bytes_across_mtu_sizes() {
    let data = message(&[], &(0..8192).map(|i| i as u8).collect::<Vec<_>>()).unwrap();
    for limit in [20, 182, 244, 512] {
        let mut assembler = Assembler::default();
        let mut sequence = 0;
        let mut complete = None;
        while let Some(frame) = frame(&data, 7, sequence, limit).unwrap() {
            assert!(frame.len() <= limit);
            let result = assembler.push(&frame).unwrap();
            if result.is_some() {
                assert!(complete.is_none());
                complete = result;
            }
            sequence += 1;
        }
        assert_eq!(complete.unwrap(), data);
        assert_eq!(assembler.info(), 7);
    }
}
#[test]
fn utf8_and_empty_nearby() {
    let data = Request::PeerGraphql {
        client_id: "706c6169-0001-8000-8000-000000000001".into(),
        channel_id: "频道".into(),
        body: vec![],
    }
    .encode()
    .unwrap();
    assert_eq!(Request::decode(&data).unwrap().encode().unwrap(), data);
    let empty = message(&[], &[]).unwrap();
    assert_eq!(nearby_body(&empty).unwrap(), b"");
    assert!(nearby_body(&data).is_err());
}
#[test]
fn file_range_checks_and_exact_decode() {
    let request = Request::FileChunk {
        client_id: "706c6169-0001-8000-8000-000000000001".into(),
        file_id: "encrypted+/=".into(),
        offset: 1u64 << 40,
        length: 8192,
    };
    let mut data = request.encode().unwrap();
    assert_eq!(Request::decode(&data).unwrap(), request);
    data.push(0);
    assert!(Request::decode(&data).is_err());
    for (offset, length) in [(0, 0), (0, 8193), (u64::MAX, 1)] {
        assert!(
            Request::FileChunk {
                client_id: "706c6169-0001-8000-8000-000000000001".into(),
                file_id: "f".into(),
                offset,
                length
            }
            .encode()
            .is_err()
        );
    }
}
#[test]
fn malformed_frames_reset_and_allow_clean_retry() {
    let data = message(&[], &[1; 40]).unwrap();
    let first = frame(&data, 1, 0, 20).unwrap().unwrap();
    let second = frame(&data, 1, 1, 20).unwrap().unwrap();
    let mut bads = vec![first.clone(), second.clone()];
    let mut version = second.clone();
    version[0] = 0x20;
    bads.push(version);
    let mut flags = second.clone();
    flags[0] |= 8;
    bads.push(flags);
    let mut id = second.clone();
    id[1] = 2;
    bads.push(id);
    let mut formerly_direction = second.clone();
    formerly_direction[0] |= 4;
    bads.push(formerly_direction);
    let mut skip = second.clone();
    skip[2] = 3;
    bads.push(skip);
    bads.push(vec![0; 9]);
    for bad in bads {
        let mut a = Assembler::default();
        a.push(&first).unwrap();
        if bad == second {
            a.push(&second).unwrap();
        }
        assert!(a.push(&bad).is_err());
        assert!(a.push(&first).unwrap().is_none());
    }
}
#[test]
fn missing_start_and_end_and_declared_limits() {
    let data = message(&[], &[1; 40]).unwrap();
    assert!(
        Assembler::default()
            .push(&frame(&data, 1, 1, 20).unwrap().unwrap())
            .is_err()
    );
    let mut full = frame(&data, 1, 0, 512).unwrap().unwrap();
    full[0] &= !2;
    assert!(Assembler::default().push(&full).is_err());
    let mut large = frame(&data, 1, 0, 512).unwrap().unwrap();
    large.splice(4..5, [0x81, 0x80, 0x80, 2]);
    assert!(Assembler::default().push(&large).is_err());
    assert!(frame(&data, 0, 0, 512).is_err());
    assert!(frame(&data, 1, 0, 7).is_err());
}
#[test]
fn response_keeps_failure_status_and_raw_bytes() {
    let bytes = response(403, &[255, 0, 1]).unwrap();
    assert_eq!(decode_response(&bytes).unwrap(), (403, &[255, 0, 1][..]));
    assert!(response(99, &[]).is_err());
    assert!(response(600, &[]).is_err());
    assert!(decode_response(&message(&[], &[]).unwrap()).is_err());
}
#[test]
fn rejects_unknown_operation_invalid_utf8_and_trailing_metadata() {
    assert!(Request::decode(&message(&[9, 1, 0, b'A'], &[]).unwrap()).is_err());
    assert!(Request::decode(&message(&[1, 1, 0, 255, 0, 0], &[]).unwrap()).is_err());
    assert!(Request::decode(&message(&[1, 1, 0, b'A', 0, 0, 9], &[]).unwrap()).is_err());
}
#[test]
fn timeout_rejects_continuation() {
    let data = message(&[], &[1; 40]).unwrap();
    let mut a = Assembler::default();
    a.push(&frame(&data, 1, 0, 20).unwrap().unwrap()).unwrap();
    a.last = Some(Instant::now() - Duration::from_secs(16));
    assert!(a.push(&frame(&data, 1, 1, 20).unwrap().unwrap()).is_err());
}

#[test]
fn peer_transport_does_not_accept_retired_app_gateway_operations() {
    for operation in [3, 4] {
        let mut metadata = vec![operation];
        string(&mut metadata, "peer").unwrap();
        let packet = message(&metadata, b"{}").unwrap();
        assert_eq!(
            Request::decode(&packet).unwrap_err().to_string(),
            "Unknown BLE operation"
        );
    }
}

#[test]
fn packed_header_and_canonical_varint_at_width_boundaries() {
    let data = message(&[], &[0xA5; 20_000]).unwrap();
    for (sequence, encoded) in [
        (0, &[0][..]),
        (127, &[0x7F]),
        (128, &[0x80, 1]),
        (999, &[0xE7, 7]),
    ] {
        let f = frame(&data, 255, sequence, 20).unwrap().unwrap();
        assert_eq!(f[0], if sequence == 0 { 0x11 } else { 0x10 });
        assert_eq!(f[1], 255);
        assert_eq!(&f[2..2 + encoded.len()], encoded);
        assert_eq!(f.len(), 20);
    }
    assert!(frame(&data, 256, 0, 20).is_err());
    assert!(
        Assembler::default()
            .push(&[1, 3, 1, 0, 0, 0, 0, 0, 0, 0, 1])
            .is_err()
    );
    for payload in [&[0x80][..], &[0x80, 0], &[0x80, 0x80, 0x80, 0x80, 0x10]] {
        let packet = [vec![0x11, 1], payload.to_vec()].concat();
        assert!(Assembler::default().push(&packet).is_err());
    }
}

#[test]
fn assembles_when_sequence_grows_to_three_bytes() {
    let data = message(&[], &vec![0xA5; 270_000]).unwrap();
    let mut assembler = Assembler::default();
    let mut result = None;
    for sequence in 0.. {
        let Some(packet) = frame(&data, 255, sequence, 20).unwrap() else {
            break;
        };
        if sequence == 16_384 {
            assert_eq!(&packet[..5], &[0x10, 255, 0x80, 0x80, 1]);
        }
        if let Some(message) = assembler.push(&packet).unwrap() {
            assert!(sequence > 16_384);
            result = Some(message);
        }
    }
    assert_eq!(result.unwrap(), data);
}

#[test]
fn discover_fits_in_one_minimum_mtu_write() {
    let message = message(&[], b"DISCOVER:").unwrap();
    let packet = frame(&message, 255, 0, 20).unwrap().unwrap();
    assert_eq!(&packet[3..], b"\x00\x09DISCOVER:");
    assert_eq!(&packet[..3], &[0x13, 255, 0]);
    assert_eq!(
        Assembler::default().push(&packet).unwrap(),
        Some(message.clone())
    );
    assert!(frame(&message, 255, 1, 20).unwrap().is_none());
}

#[test]
fn direction_bit_is_reserved_even_on_an_otherwise_complete_frame() {
    let message = message(&[], b"DISCOVER:").unwrap();
    let mut packet = vec![0x17, 1, 0];
    packet.extend(message);
    assert!(Assembler::default().push(&packet).is_err());
}

#[test]
fn message_lengths_use_canonical_uleb128_at_width_boundaries() {
    for (length, encoded) in [
        (0, &[0][..]),
        (127, &[0x7f]),
        (128, &[0x80, 1]),
        (16_384, &[0x80, 0x80, 1]),
    ] {
        let data = vec![0xaa; length];
        let packet = message(&data, &data).unwrap();
        assert_eq!(&packet[..2 * encoded.len()], [encoded, encoded].concat());
        assert_eq!(parts(&packet).unwrap(), (data.as_slice(), data.as_slice()));
    }
    let metadata = vec![1; 65_536];
    let body = vec![2; MAX_BODY];
    let packet = message(&metadata, &body).unwrap();
    assert_eq!(&packet[..7], &[0x80, 0x80, 4, 0x80, 0x80, 0x80, 2]);
    assert_eq!(
        parts(&packet).unwrap(),
        (metadata.as_slice(), body.as_slice())
    );
}

#[test]
fn length_fields_can_cross_a_fragment_boundary() {
    let metadata = vec![1; 16_384];
    let body = vec![2; 16_384];
    let packet = message(&metadata, &body).unwrap();
    let mut assembler = Assembler::default();
    let mut result = None;
    for sequence in 0.. {
        let Some(fragment) = frame(&packet, 1, sequence, MIN_FRAME_LIMIT).unwrap() else {
            break;
        };
        if sequence == 0 {
            assert_eq!(&fragment[3..], &[0x80, 0x80, 1, 0x80, 0x80]);
        }
        result = assembler.push(&fragment).unwrap();
    }
    assert_eq!(result, Some(packet));
}

#[test]
fn rejects_invalid_length_prefixes_without_falling_back() {
    for invalid in [
        &[0][..],
        &[0, 0x80],
        &[0x80, 0, 0],
        &[0, 0x80, 0],
        &[0, 0xff, 0xff, 0xff, 0xff, 0x10],
        &[0x81, 0x80, 4, 0],
        &[0, 0x81, 0x80, 0x80, 2],
        &[0, 0, 0, 0, 0, 0, 0, 0],
        &[1, 1, b'a'],
        &[0, 0, b'x'],
    ] {
        assert!(parts(invalid).is_err(), "{invalid:02x?}");
        let mut frame = vec![0x13, 1, 0];
        frame.extend_from_slice(invalid);
        assert!(Assembler::default().push(&frame).is_err(), "{invalid:02x?}");
    }
}
