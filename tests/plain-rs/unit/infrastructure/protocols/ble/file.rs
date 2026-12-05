use super::*;

#[test]
fn file_exchange_encrypts_request_and_binds_reply_to_one_request() {
    let secret = [42; 32];
    let public = hpke::public_key(&secret);
    let plaintext = b"file reference and range";
    let (wire, client_key) = seal_request(&public, plaintext).unwrap();
    assert_eq!(wire.len(), plaintext.len() + 49);
    let (decoded, server_key) = open_request_with_key(&secret, &wire).unwrap();
    assert_eq!(decoded, plaintext);
    let reply = vec![0x55; 8192];
    let sealed = server_key.seal(&reply).unwrap();
    assert_eq!(sealed.len(), reply.len() + 40);
    assert_eq!(client_key.open(&sealed).unwrap(), reply);

    let (_, another_request) = seal_request(&public, plaintext).unwrap();
    assert!(another_request.open(&sealed).is_err());

    let (_, client_key) = seal_request(&public, plaintext).unwrap();
    assert!(client_key.open(&reply).is_err());

    let (wire, client_key) = seal_request(&public, plaintext).unwrap();
    let (_, server_key) = open_request_with_key(&secret, &wire).unwrap();
    let mut damaged = server_key.seal(&reply).unwrap();
    damaged[24] ^= 1;
    assert!(client_key.open(&damaged).is_err());
}
