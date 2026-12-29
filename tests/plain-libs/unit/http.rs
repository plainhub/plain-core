use super::*;
#[test]
fn bytes_headers_and_uri_parts_keep_shared_storage_and_validation() {
    let bytes = bytes::Bytes::from(vec![b'a'; 512]);
    let header = HeaderValue::from_maybe_shared(bytes.clone()).unwrap();
    assert_eq!(header.as_bytes().as_ptr(), bytes.as_ptr());
    assert!(HeaderValue::from_bytes(b"ok\r\nx:bad").is_err());
    assert!(HeaderName::from_bytes(b"bad name").is_err());
    let uri: Uri = "https://example.test:8443/a%2Fb?q=1".parse().unwrap();
    assert_eq!(uri.host(), Some("example.test"));
    assert_eq!(uri.path_and_query().unwrap(), "/a%2Fb?q=1");
    let request = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header("x-test", "yes")
        .body(bytes.clone())
        .unwrap();
    let (parts, body) = request.into_parts();
    let request = Request::from_parts(parts, body);
    assert_eq!(request.body().as_ptr(), bytes.as_ptr());
}

#[test]
fn integer_formats_and_status_code_bounds() {
    let mut buf = crate::itoa::Buffer::new();
    for i in i16::MIN..=i16::MAX {
        assert_eq!(buf.format(i), i.to_string());
        let code = crate::http::StatusCode::from_u16(i as u16);
        if (100..=999).contains(&i) {
            let code = code.unwrap();
            assert_eq!(code.as_str(), i.to_string());
            assert_eq!(code.as_bytes_with_space(), format!("{i} ").as_bytes());
            assert_eq!(
                crate::http::StatusCode::from_bytes(code.as_bytes()).unwrap(),
                code
            );
        } else {
            assert!(code.is_err());
        }
    }
    for i in [i128::MIN, i128::MAX, -1, 0, 1] {
        assert_eq!(buf.format(i), i.to_string());
        assert_eq!(buf.format(i as u128), (i as u128).to_string());
    }
}

#[test]
fn header_iterator_thread_bounds_do_not_require_both_send_and_sync() {
    fn send<T: Send>() {}
    fn sync<T: Sync>() {}
    type SyncOnly = std::sync::MutexGuard<'static, u8>;
    send::<header::Iter<'_, SyncOnly>>();
    sync::<header::Iter<'_, SyncOnly>>();
    send::<header::ValueDrain<'_, std::cell::Cell<u8>>>();
    sync::<header::ValueDrain<'_, SyncOnly>>();
}

#[test]
fn header_names_normalize_and_validate_across_the_scratch_buffer_limit() {
    assert_eq!(
        HeaderName::from_bytes(b"Content-Type").unwrap(),
        header::CONTENT_TYPE
    );
    for len in [1, 63, 64, 65, 128] {
        let mut bytes = vec![b'A'; len];
        let name = HeaderName::from_bytes(&bytes).unwrap();
        assert_eq!(name.as_str(), "a".repeat(len));
        assert!(HeaderName::from_lowercase(&bytes).is_err());
        bytes[len - 1] = 0;
        assert!(HeaderName::from_bytes(&bytes).is_err());
    }
}
