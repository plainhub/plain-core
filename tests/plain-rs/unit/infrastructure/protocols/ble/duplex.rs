use super::*;
use crate::infrastructure::protocols::ble::Decoder;

fn local_request(body: &[u8]) -> Vec<u8> {
    HttpRequest::new("POST", "/peer_graphql", body.to_vec()).header("c-id", "local").encode().unwrap()
}

fn frame(wire: &[u8]) -> DuplexFrame {
    let mut decoder = Decoder::default();
    let frames = decoder.push(wire).unwrap();
    let StreamFrame::Duplex(frame) = frames.into_iter().next().unwrap() else {
        panic!("expected duplex frame");
    };
    frame
}

#[test]
fn simultaneous_requests_use_independent_ids_and_responses_are_never_requests() {
    let mut a = DuplexState::default();
    let mut b = DuplexState::default();
    a.expect_peer("b").unwrap();
    b.expect_peer("a").unwrap();
    let a_request = HttpRequest::new("POST", "/peer_graphql", vec![1]).header("c-id", "a").encode().unwrap();
    let b_request = HttpRequest::new("POST", "/peer_graphql", vec![2]).header("c-id", "b").encode().unwrap();
    let (a_id, a_wire) = a.request(&a_request).unwrap();
    let (b_id, b_wire) = b.request(&b_request).unwrap();
    assert_eq!(a_id, b_id);
    assert!(a.accept(&frame(&b_wire)));
    assert!(b.accept(&frame(&a_wire)));
    assert!(!a.accept(&frame(&b_wire)));
    let a_reply = a.reply(b_id, b"a response").unwrap();
    let b_reply = b.reply(a_id, b"b response").unwrap();
    assert!(a.accept(&frame(&b_reply)));
    assert!(b.accept(&frame(&a_reply)));
    assert!(!a.accept(&frame(&b_reply)));
    assert!(a.reply(b_id, b"duplicate").is_err());
}

#[test]
fn out_of_order_reply_cancel_and_unrelated_ids_are_safe() {
    let mut state = DuplexState::default();
    let (first, _) = state.request(&local_request(b"first")).unwrap();
    let (second, _) = state.request(&local_request(b"second")).unwrap();
    let response = |id| frame(&DuplexFrame::encode(DuplexDirection::Response, id, b"reply").unwrap());
    assert!(state.accept(&response(second)));
    state.cancel(first);
    assert!(!state.accept(&response(first)));
    assert!(!state.accept(&response(second)));
    assert!(!state.accept(&response(100)));
}

#[test]
fn exchange_ids_do_not_wrap_and_pending_are_bounded() {
    let mut state = DuplexState::default();
    for _ in 0..MAX_PENDING {
        state.request(&local_request(b"pending")).unwrap();
    }
    assert!(state.request(&local_request(b"overflow")).is_err());
    let mut state = DuplexState { last_outgoing: u32::MAX - 1, ..Default::default() };
    let (id, _) = state.request(&local_request(b"last")).unwrap();
    assert_eq!(id, u32::MAX);
    state.cancel(id);
    assert!(state.request(&local_request(b"would wrap")).is_err());
}

#[test]
fn file_payload_and_legacy_frames_can_be_split_without_changing_bytes() {
    use crate::infrastructure::protocols::ble::encode;
    let bytes = (0..8192).map(|i| i as u8).collect::<Vec<_>>();
    let mut wire = encode(Channel::Nearby, b"legacy").unwrap();
    wire.extend(DuplexFrame::encode(DuplexDirection::Response, 17, &bytes).unwrap());
    let mut decoder = Decoder::default();
    let mut frames = Vec::new();
    for chunk in wire.chunks(255) {
        frames.extend(decoder.push(chunk).unwrap());
    }
    assert_eq!(frames, vec![
        StreamFrame::Legacy(Channel::Nearby, b"legacy".to_vec()),
        StreamFrame::Duplex(DuplexFrame { direction: DuplexDirection::Response, id: 17, payload: bytes }),
    ]);
}

#[test]
fn association_requires_verified_matching_peer_and_scopes_file_requests() {
    let mut state = DuplexState::default();
    state.expect_peer("paired").unwrap();
    let file = HttpRequest::new("GET", "/fs?id=fixture", vec![]).header("c-id", "paired").encode().unwrap();
    let request = |id, payload| DuplexFrame { direction: DuplexDirection::Request, id, payload };
    assert!(!state.accept(&request(1, file.clone())));
    assert!(!state.can_request(&file));
    assert!(state.bind_peer("wrong").is_err());
    assert_eq!(state.verified_peer(), None);
    state.bind_peer("paired").unwrap();
    assert!(state.can_request(&file));
    assert!(state.accept(&request(2, file)));
    assert!(!state.accept(&request(3, HttpRequest::new("POST", "/peer_graphql", vec![1]).header("c-id", "wrong").encode().unwrap())));
}
