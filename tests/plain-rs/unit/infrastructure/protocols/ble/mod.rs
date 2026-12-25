use super::*;

#[test]
fn fixed_request_and_reply_wire_vectors() {
    let request = HttpRequest::new("POST", "/init", vec![]).header("c-id", "abc");
    let data = request.encode().unwrap();
    assert_eq!(data, b"\x01\x05/init\x01\x04c-id\x03abc");
    assert_eq!(HttpRequest::decode(&data).unwrap(), request);
    assert_eq!(frame(&data, 0x78, 0, 512).unwrap().unwrap(), [vec![0x23, 0x78, 0], data].concat());

    let headers = vec![("content-range".into(), b"bytes 2-7/17".to_vec())];
    let reply = HttpResponse { status: 206, headers, body: b"ared a" };
    let data = reply.encode().unwrap();
    assert_eq!(data, b"\xce\x00\x01\x0dcontent-range\x0cbytes 2-7/17ared a");
    assert_eq!(HttpResponse::decode(&data).unwrap(), reply);
}
#[test]
fn assembler_roundtrips_all_bytes_across_mtu_sizes() {
    let data = nearby_message(&[], &(0..8192).map(|i| i as u8).collect::<Vec<_>>()).unwrap();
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
fn url_lengths_and_multiple_headers_use_uleb128_and_keep_order() {
    for (size, encoded) in [(127, &[0x7f][..]), (128, &[0x80, 1]), (300, &[0xac, 2])] {
        let prefix = "/fs?id=a%2Fb&action=PREVIEW&size=SM&v=";
        let target = format!("{prefix}{}", "x".repeat(size - prefix.len()));
        let request = HttpRequest::new("GET", target, vec![0, 255])
            .header("accept", "image/jpeg")
            .header("accept", "image/png")
            .header("range", "bytes=2-7");
        let data = request.encode().unwrap();
        assert_eq!(&data[1..1 + encoded.len()], encoded);
        assert_eq!(HttpRequest::decode(&data).unwrap(), request);
    }
}

#[test]
fn invalid_http_parameters_and_old_wire_are_rejected() {
    for bytes in [
        &b"\x09\x01/\x00"[..],
        b"\x00\x80\x00/\x00",
        b"\x00\x01/\x01\x04x",
        b"\x00\x01/\x01\x01x\x01\x0a",
        b"\x00\x08//host/x\x00",
        b"\x00\x03/x#\x00",
        b"\x29\x02\x01\x24\x00old-operation-frame",
    ] {
        assert!(HttpRequest::decode(bytes).is_err());
    }
}

#[test]
fn malformed_frames_reset_and_allow_clean_retry() {
    let data = nearby_message(&[], &[1; 40]).unwrap();
    let first = frame(&data, 1, 0, 20).unwrap().unwrap();
    let second = frame(&data, 1, 1, 20).unwrap().unwrap();
    let mut bads = vec![first.clone(), second.clone()];
    let mut version = second.clone();
    version[0] = 0x10;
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
fn assembler_waits_for_end_without_a_complete_message_length() {
    let data = b"\x01\x05/init\x00";
    assert!(Assembler::default().push(&[0x22, 1, 1, 0]).is_err());
    let mut a = Assembler::default();
    let mut packet = frame(data, 1, 0, 512).unwrap().unwrap();
    packet[0] &= !END;
    assert!(a.push(&packet).unwrap().is_none());
    assert_eq!(a.push(&[0x22, 1, 1, 255]).unwrap().unwrap(), [data.as_slice(), &[255]].concat());
    assert!(frame(data, 0, 0, 512).is_err());
    assert!(frame(data, 1, 0, 7).is_err());
    assert!(frame(&vec![0; MAX_MESSAGE + 1], 1, 0, 512).is_err());
}

#[test]
fn timeout_rejects_continuation() {
    let data = nearby_message(&[], &[1; 40]).unwrap();
    let mut a = Assembler::default();
    a.push(&frame(&data, 1, 0, 20).unwrap().unwrap()).unwrap();
    a.last = Some(Instant::now() - Duration::from_secs(16));
    assert!(a.push(&frame(&data, 1, 1, 20).unwrap().unwrap()).is_err());
}

#[test]
fn packed_header_and_canonical_varint_at_width_boundaries() {
    let data = nearby_message(&[], &[0xA5; 20_000]).unwrap();
    for (sequence, encoded) in [
        (0, &[0][..]),
        (127, &[0x7F]),
        (128, &[0x80, 1]),
        (999, &[0xE7, 7]),
    ] {
        let f = frame(&data, 255, sequence, 20).unwrap().unwrap();
        assert_eq!(f[0], if sequence == 0 { 0x21 } else { 0x20 });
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
        let packet = [vec![0x21, 1], payload.to_vec()].concat();
        assert!(Assembler::default().push(&packet).is_err());
    }
}

#[test]
fn assembles_when_sequence_grows_to_three_bytes() {
    let data = nearby_message(&[], &vec![0xA5; 270_000]).unwrap();
    let mut assembler = Assembler::default();
    let mut result = None;
    for sequence in 0.. {
        let Some(packet) = frame(&data, 255, sequence, 20).unwrap() else {
            break;
        };
        if sequence == 16_384 {
            assert_eq!(&packet[..5], &[0x20, 255, 0x80, 0x80, 1]);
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
    let message = nearby_message(&[], b"DISCOVER:").unwrap();
    let packet = frame(&message, 255, 0, 20).unwrap().unwrap();
    assert_eq!(&packet[3..], b"\x00\x09DISCOVER:");
    assert_eq!(&packet[..3], &[0x23, 255, 0]);
    assert_eq!(
        Assembler::default().push(&packet).unwrap(),
        Some(message.clone())
    );
    assert!(frame(&message, 255, 1, 20).unwrap().is_none());
}

#[test]
fn direction_bit_is_reserved_even_on_an_otherwise_complete_frame() {
    let message = nearby_message(&[], b"DISCOVER:").unwrap();
    let mut packet = vec![0x27, 1, 0];
    packet.extend(message);
    assert!(Assembler::default().push(&packet).is_err());
}

#[test]
fn nearby_lengths_use_canonical_uleb128_at_width_boundaries() {
    for (length, encoded) in [
        (0, &[0][..]),
        (127, &[0x7f]),
        (128, &[0x80, 1]),
        (16_384, &[0x80, 0x80, 1]),
    ] {
        let data = vec![0xaa; length];
        let packet = nearby_message(&data, &data).unwrap();
        assert_eq!(&packet[..2 * encoded.len()], [encoded, encoded].concat());
        assert_eq!(nearby_parts(&packet).unwrap(), (data.as_slice(), data.as_slice()));
    }
    let metadata = vec![1; 65_536];
    let body = vec![2; MAX_BODY];
    let packet = nearby_message(&metadata, &body).unwrap();
    assert_eq!(&packet[..7], &[0x80, 0x80, 4, 0x80, 0x80, 0x80, 2]);
    assert_eq!(
        nearby_parts(&packet).unwrap(),
        (metadata.as_slice(), body.as_slice())
    );
}

#[test]
fn length_fields_can_cross_a_fragment_boundary() {
    let metadata = vec![1; 16_384];
    let body = vec![2; 16_384];
    let packet = nearby_message(&metadata, &body).unwrap();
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
fn nearby_rejects_invalid_length_prefixes() {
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
        assert!(nearby_parts(invalid).is_err(), "{invalid:02x?}");
    }
}

#[test]
fn http_head_and_body_use_the_same_wire_encoding_for_reads() {
    for method in ["GET", "HEAD"] {
        let request = HttpRequest::new(method, "/fs?id=demo&action=DOWNLOAD", vec![7; 100])
            .header("c-id", "actor").header("c-cid", "channel").header("range", "bytes=0-9");
        let wire = request.encode().unwrap();
        assert_eq!(wire, [request.encode_head().unwrap(), request.body.clone()].concat());
        assert_eq!(HttpRequest::decode(&wire).unwrap(), request);
    }
}

#[test]
fn stream_rejoins_split_messages_and_rejects_a_bad_channel() {
    let nearby = nearby_message(&[], b"DISCOVER:").unwrap();
    let http = HttpRequest::new("POST", "/init", vec![]).encode().unwrap();
    let nearby_frame = encode(Channel::Nearby, &nearby).unwrap();
    assert_eq!(nearby_frame[1], nearby.len() as u8);
    let mut bytes = nearby_frame;
    bytes.extend(encode(Channel::Http, &http).unwrap());
    let mut decoder = Decoder::default();
    assert!(decoder.push(&bytes[..4]).unwrap().is_empty());
    assert_eq!(
        decoder.push(&bytes[4..]).unwrap(),
        vec![StreamFrame::Legacy(Channel::Nearby, nearby), StreamFrame::Legacy(Channel::Http, http)]
    );
    let wide = vec![0xab; 200];
    let frame = encode(Channel::Http, &wide).unwrap();
    assert_eq!(&frame[..3], &[Channel::Http as u8, 0xc8, 0x01]);
    let mut decoder = Decoder::default();
    assert!(decoder.push(&frame[..2]).unwrap().is_empty());
    assert_eq!(decoder.push(&frame[2..]).unwrap(), vec![StreamFrame::Legacy(Channel::Http, wide)]);
    assert!(decoder.push(&[0, 0, 0, 0, 1, 1]).is_err());
    assert!(decoder.push(&[Channel::Http as u8, 0]).is_err());
    assert!(encode(Channel::Nearby, &[]).is_err());
    assert!(encode(Channel::Http, &vec![0; MAX_MESSAGE + 1]).is_err());
    assert!(Channel::parse("nearby").is_ok());
    assert!(Channel::parse("gatt").is_err());
}

#[test]
fn negotiated_duplex_frame_is_decoded() {
    // Duplex marker, length, request direction, exchange ID, payload.
    let wire = [0x82, 6, 0, 1, 0, 0, 0, 42];
    let mut decoder = Decoder::default();
    assert_eq!(decoder.push(&wire).unwrap(), vec![StreamFrame::Duplex(DuplexFrame {
        direction: DuplexDirection::Request, id: 1, payload: vec![42],
    })]);
}
