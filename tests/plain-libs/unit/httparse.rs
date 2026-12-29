use super::*;
#[test]
fn fragmented_header_parse_borrows_input_and_rejects_control_characters() {
    let input = b"GET /path HTTP/1.1\r\nHost: example.test\r\n\r\nbody";
    for split in 0..input.len() - 4 {
        let mut headers = [EMPTY_HEADER; 4];
        let mut request = Request::new(&mut headers);
        assert!(matches!(
            request.parse(&input[..split]),
            Ok(Status::Partial)
        ));
    }
    let mut headers = [EMPTY_HEADER; 4];
    let mut request = Request::new(&mut headers);
    let used = request.parse(input).unwrap().unwrap();
    assert_eq!(&input[used..], b"body");
    assert!(
        input
            .as_ptr_range()
            .contains(&request.headers[0].value.as_ptr())
    );
    for bad in [
        b"GET / HTTP/1.1\r\nBad Name: value\r\n\r\n".as_slice(),
        b"GET / HTTP/1.1\r\nX: a\0b\r\n\r\n",
    ] {
        let mut headers = [EMPTY_HEADER; 4];
        assert!(Request::new(&mut headers).parse(bad).is_err());
    }
}

#[test]
fn fragmented_post_and_extension_methods_borrow_exact_fields() {
    for method in ["GET", "POST", "POSTX", "PATCH"] {
        let input = format!("\r\n{method} /items HTTP/1.1\nX-Name: \tvalue \t\nEmpty:\n\nbody");
        let bytes = input.as_bytes();
        let end = bytes.len() - 4;
        for split in 0..end {
            let mut headers = [EMPTY_HEADER; 2];
            assert_eq!(
                Request::new(&mut headers).parse(&bytes[..split]),
                Ok(Status::Partial)
            );
        }
        let mut headers = [EMPTY_HEADER; 2];
        let mut req = Request::new(&mut headers);
        assert_eq!(req.parse(bytes), Ok(Status::Complete(end)));
        assert_eq!(req.method, Some(method));
        assert_eq!(req.method.unwrap().as_ptr(), bytes[2..].as_ptr());
        assert_eq!(req.path, Some("/items"));
        assert_eq!(
            req.headers[0],
            Header {
                name: "X-Name",
                value: b"value"
            }
        );
        assert_eq!(
            req.headers[1],
            Header {
                name: "Empty",
                value: b""
            }
        );
        for field in [
            req.path.unwrap().as_bytes(),
            req.headers[0].name.as_bytes(),
            req.headers[0].value,
        ] {
            assert!(bytes.as_ptr_range().contains(&field.as_ptr()));
        }
        let mut short = [EMPTY_HEADER; 1];
        assert_eq!(
            Request::new(&mut short).parse(bytes),
            Err(Error::TooManyHeaders)
        );
    }
}

#[test]
fn response_cursor_preserves_reason_folding_and_body_offset() {
    let input = b"HTTP/1.1 200 All Good\r\nBad Name: skip\r\nX \t: one\r\n two\r\n\r\nbody";
    let mut config = ParserConfig::default();
    config
        .allow_spaces_after_header_name_in_responses(true)
        .ignore_invalid_headers_in_responses(true)
        .allow_obsolete_multiline_headers_in_responses(true);
    let mut headers = [EMPTY_HEADER; 1];
    let mut res = Response::new(&mut headers);
    assert_eq!(
        config.parse_response(&mut res, input),
        Ok(Status::Complete(input.len() - 4))
    );
    assert_eq!(res.reason, Some("All Good"));
    assert_eq!(
        res.headers[0],
        Header {
            name: "X",
            value: b"one\r\n two"
        }
    );
    for line in [b"HTTP/1.0 204\n\n".as_slice(), b"HTTP/1.0 204 \xff\r\n\r\n"] {
        let mut res = Response::new(&mut []);
        assert_eq!(res.parse(line), Ok(Status::Complete(line.len())));
        assert_eq!(res.reason, Some(""));
    }
}

#[test]
fn header_storage_is_reusable_after_partial_and_failed_parses() {
    let mut storage = [EMPTY_HEADER; 2];
    let mut req = Request::new(&mut storage);
    let input = b"GET / HTTP/1.1\r\nA: 1\r\nB: 2\r\n\r\n";
    assert_eq!(req.parse(&input[..input.len() - 1]), Ok(Status::Partial));
    assert_eq!(req.headers.len(), 2);
    assert_eq!(
        req.parse(b"GET / HTTP/1.1\r\nA: 1\r\nB: \0"),
        Err(Error::HeaderValue)
    );
    assert_eq!(req.headers.len(), 2);
    assert_eq!(req.parse(input), Ok(Status::Complete(input.len())));

    let mut slots = [MaybeUninit::uninit(); 3];
    let mut direct = Request::new(&mut []);
    let mut config = ParserConfig::default();
    config.allow_multiple_spaces_in_request_line_delimiters(true);
    let padded = b"GET  /   HTTP/1.1\r\nA: 1\r\nB: 2\r\n\r\n";
    assert_eq!(
        config.parse_request_with_uninit_headers(&mut direct, padded, &mut slots),
        Ok(Status::Complete(padded.len()))
    );
    assert_eq!(req, direct);

    let mut standalone = [EMPTY_HEADER; 3];
    let (used, headers) = parse_headers(b"A: 1\r\nB: 2\r\n\r\nbody", &mut standalone)
        .unwrap()
        .unwrap();
    assert_eq!(used, 14);
    assert_eq!(headers, req.headers);
}
