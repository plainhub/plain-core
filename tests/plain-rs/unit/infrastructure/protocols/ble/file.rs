use super::*;

#[test]
fn file_exchange_leaves_request_readable_and_binds_encrypted_reply() {
    let secret = [42; 32];
    let public = hpke::public_key(&secret);
    let plaintext = b"file reference and range";
    let (wire, client_key) = encode_request(&public, plaintext).unwrap();
    assert_eq!(wire.len(), plaintext.len() + 33);
    assert_eq!(&wire[33..], plaintext);
    let (decoded, server_key) = decode_request_with_key(&secret, &wire).unwrap();
    assert_eq!(decoded, plaintext);
    let reply = vec![0x55; 8192];
    let sealed = server_key.seal(&reply).unwrap();
    assert_eq!(sealed.len(), reply.len() + 40);
    assert_eq!(client_key.open(&sealed).unwrap(), reply);

    let (wire, client_key) = encode_request(&public, plaintext).unwrap();
    let mut changed = wire;
    changed[33] ^= 1;
    let (_, server_key) = decode_request_with_key(&secret, &changed).unwrap();
    assert!(client_key.open(&server_key.seal(&reply).unwrap()).is_err());

    let (_, another_request) = encode_request(&public, plaintext).unwrap();
    assert!(another_request.open(&sealed).is_err());

    let (_, client_key) = encode_request(&public, plaintext).unwrap();
    assert!(client_key.open(&reply).is_err());

    let (wire, client_key) = encode_request(&public, plaintext).unwrap();
    let (_, server_key) = decode_request_with_key(&secret, &wire).unwrap();
    let mut damaged = server_key.seal(&reply).unwrap();
    damaged[24] ^= 1;
    assert!(client_key.open(&damaged).is_err());
}
