use super::*;

#[test]
fn config_preserves_chains_mixed_sections_line_endings_and_alpn() {
    let (certificate, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (second_certificate, second_key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let certificate = String::from_utf8(certificate).unwrap();
    let key = String::from_utf8(key).unwrap();
    let second_certificate = String::from_utf8(second_certificate).unwrap();
    let chain = format!("text before PEM\n{key}{certificate}{second_certificate}");
    let mixed_key = format!("{certificate}{key}");
    let configured = config(chain.as_bytes(), mixed_key.as_bytes()).unwrap();
    assert_eq!(
        configured.alpn_protocols,
        [b"h2".to_vec(), b"http/1.1".to_vec()]
    );
    assert_eq!(
        signature(chain.as_bytes()).unwrap(),
        signature(certificate.as_bytes()).unwrap()
    );
    assert!(
        config(
            certificate.replace('\n', "\r\n").as_bytes(),
            key.replace('\n', "\r\n").as_bytes()
        )
        .is_ok()
    );
    assert!(config(certificate.trim_end().as_bytes(), key.trim_end().as_bytes()).is_ok());
    assert!(
        config(
            certificate.as_bytes(),
            second_key.as_slice()
        )
        .is_err()
    );
}

#[test]
fn pem_failures_are_rejected_without_skipping_a_malformed_recognized_section() {
    let (certificate, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let certificate = String::from_utf8(certificate).unwrap();
    let key = String::from_utf8(key).unwrap();
    for malformed in [
        "-----BEGIN CERTIFICATE-----\n@@@\n-----END CERTIFICATE-----\n",
        "-----BEGIN CERTIFICATE-----\nAQID\n",
        "-----BEGIN CERTIFICATE-----\nAQID\n-----END PRIVATE KEY-----\n",
    ] {
        assert!(signature(malformed.as_bytes()).is_err());
        assert!(config(malformed.as_bytes(), key.as_bytes()).is_err());
    }
    let bad_key = "-----BEGIN PRIVATE KEY-----\n@@@\n-----END PRIVATE KEY-----\n";
    assert!(config(certificate.as_bytes(), format!("{bad_key}{key}").as_bytes()).is_err());
    assert!(config(format!("{certificate}{bad_key}").as_bytes(), key.as_bytes()).is_err());
    assert!(config(b"", key.as_bytes()).is_err());
    assert_eq!(
        config(certificate.as_bytes(), b"no key").err().as_deref(),
        Some("TLS private key is missing")
    );
}

#[test]
fn private_key_reader_preserves_all_three_pem_encodings_and_first_key_selection() {
    for (label, kind) in [
        ("RSA PRIVATE KEY", "pkcs1"),
        ("EC PRIVATE KEY", "sec1"),
        ("PRIVATE KEY", "pkcs8"),
    ] {
        let pem = format!("-----BEGIN {label}-----\nAQID\n-----END {label}-----\n");
        let key = PrivateKeyDer::pem_slice_iter(pem.as_bytes())
            .next()
            .unwrap()
            .unwrap();
        assert_eq!(key.secret_der(), [1, 2, 3]);
        assert_eq!(
            match key {
                PrivateKeyDer::Pkcs1(_) => "pkcs1",
                PrivateKeyDer::Sec1(_) => "sec1",
                PrivateKeyDer::Pkcs8(_) => "pkcs8",
                _ => unreachable!(),
            },
            kind
        );
    }
    let (certificate, key) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let certificate = String::from_utf8(certificate).unwrap();
    let key = String::from_utf8(key).unwrap();
    let following = "-----BEGIN PRIVATE KEY-----\n@@@\n-----END PRIVATE KEY-----\n";
    assert!(
        config(
            certificate.as_bytes(),
            format!("{key}{following}").as_bytes()
        )
        .is_ok()
    );
}
#[test]
fn persists_rotates_and_rejects_invalid_identity() {
    let dir = std::env::temp_dir().join(format!("plain-mobile-tls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("identity.json");
    let first = load(&path).unwrap();
    assert_eq!(first, load(&path).unwrap());
    assert!(!signature(&first.0).unwrap().is_empty());
    let second = generate(&path).unwrap();
    assert_ne!(signature(&first.0).unwrap(), signature(&second.0).unwrap());
    assert!(save(&path, &first.0, &second.1).is_err());
    assert_eq!(second, load(&path).unwrap());
    assert!(signature(b"invalid PEM").is_err());
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn rejects_truncated_and_overflowing_der() {
    for bytes in [
        &[0x30, 0x80][..],
        &[0x30, 0x82, 0xff][..],
        &[0x30, 0x01][..],
        &[0x30, 0x89, 0, 0, 0, 0, 0, 0, 0, 0, 0][..],
    ] {
        let mut input = bytes;
        assert!(tlv(&mut input, 0x30).is_err());
    }
}

#[test]
fn configured_pem_identity_is_shared_by_restart_and_certificate_rotation() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let certificate = directory.path().join("cert.pem");
    let key = directory.path().join("key.pem");
    let source = IdentitySource::Pem {
        certificate: certificate.clone(),
        key: key.clone(),
    };
    let first = source.identity().unwrap();
    assert_eq!(source.identity().unwrap(), first);
    source.action(r#"{"action":"generate"}"#).unwrap();
    let rotated = source.identity().unwrap();
    assert_ne!(rotated.0, first.0);
    assert_eq!(rotated.0, std::fs::read(certificate).unwrap());
    assert_eq!(rotated.1, std::fs::read(key).unwrap());
    assert!(!directory.path().join("tls-identity.json").exists());
}

#[test]
fn pkcs12_import_persists_a_matching_identity_and_failed_import_preserves_it() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let sources = [
        IdentitySource::Json(directory.path().join("identity.json")),
        IdentitySource::Pem {
            certificate: directory.path().join("cert.pem"),
            key: directory.path().join("key.pem"),
        },
    ];
    let bytes = include_bytes!("../../../../plain-rs/testdata/crypto/pkcs12/aes-sha256.p12");
    let data = plain_libs::utils::base64::base64_encode(bytes);
    let expected = plain_libs::tls::decode_pkcs12(bytes, "password").unwrap();
    for source in sources {
        source.identity().unwrap();
        let result = source
            .action(
                &json!({"action": "importPkcs12", "data": data, "password": "password"})
                    .to_string(),
            )
            .unwrap();
        assert_eq!(
            plain_libs::serde_json::from_str::<Value>(&result).unwrap()["signature"],
            json!(signature(&expected.0).unwrap())
        );
        assert_eq!(source.identity().unwrap(), expected);
        config(&expected.0, &expected.1).unwrap();
        for (data, password) in [(data.as_str(), "wrong"), ("invalid", "password")] {
            assert!(
                source
                    .action(
                        &json!({"action": "importPkcs12", "data": data, "password": password})
                            .to_string()
                    )
                    .is_err()
            );
            assert_eq!(source.identity().unwrap(), expected);
        }
    }
}

#[test]
fn certificate_fingerprint_hashes_the_leaf_der() {
    use sha2::{Digest, Sha256};
    let (leaf, _) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let (other, _) = plain_libs::tls::generate_pem(&["localhost".into()]).unwrap();
    let der = CertificateDer::from_pem_slice(&leaf).unwrap();
    let expected = plain_libs::utils::hex::bytes_to_hex(&Sha256::digest(der.as_ref()));
    assert_eq!(
        ServerCertificate::from_pem(&leaf).unwrap().sha256(),
        expected
    );
    let chain = format!(
        "{}{}",
        String::from_utf8(leaf).unwrap().replace('\n', "\r\n"),
        std::str::from_utf8(&other).unwrap()
    );
    assert_eq!(ServerCertificate::from_pem(chain.as_bytes()).unwrap().sha256(), expected);
    assert_ne!(
        ServerCertificate::from_pem(&other).unwrap().sha256(),
        expected
    );
    assert!(ServerCertificate::from_pem(b"invalid certificate").is_err());
}

#[tokio::test]
async fn tls13_prefers_hybrid_but_keeps_the_same_identity_for_classical_clients() {
    use rustls::{
        ClientConfig, NamedGroup, RootCertStore,
        pki_types::ServerName,
        version::{TLS12, TLS13},
    };
    use std::sync::Arc;
    use tokio_rustls::{TlsAcceptor, TlsConnector};

    let (certificate, key) = plain_libs::tls::decode_pkcs12(
        include_bytes!("../../../../plain-rs/testdata/crypto/pkcs12/aes-sha256.p12"),
        "password",
    )
    .unwrap();
    let leaf = CertificateDer::from_pem_slice(&certificate).unwrap();
    let identity = Arc::new(config(&certificate, &key).unwrap());
    let mut roots = RootCertStore::empty();
    roots.add(leaf.clone()).unwrap();

    // The first client uses the default group preference; the second mimics a classical client.
    for (version, classical_only, expected, alpn) in [
        (&TLS13, false, NamedGroup::X25519MLKEM768, b"h2".as_slice()),
        (&TLS13, true, NamedGroup::X25519, b"http/1.1".as_slice()),
        (&TLS12, true, NamedGroup::X25519, b"http/1.1".as_slice()),
    ] {
        let mut provider = identity.crypto_provider().as_ref().clone();
        if classical_only {
            provider
                .kx_groups
                .retain(|group| group.name() == NamedGroup::X25519);
        }
        let mut client = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[version])
            .unwrap()
            .with_root_certificates(roots.clone())
            .with_no_client_auth();
        client.alpn_protocols = vec![alpn.to_vec()];
        let connector = TlsConnector::from(Arc::new(client));
        let acceptor = TlsAcceptor::from(identity.clone());
        let (server_io, client_io) = tokio::io::duplex(16 * 1024);
        let (server, client) = tokio::join!(
            acceptor.accept(server_io),
            connector.connect(ServerName::try_from("localhost").unwrap(), client_io),
        );
        let server = server.unwrap();
        let client = client.unwrap();
        assert_eq!(
            server
                .get_ref()
                .1
                .negotiated_key_exchange_group()
                .unwrap()
                .name(),
            expected
        );
        assert_eq!(
            client
                .get_ref()
                .1
                .negotiated_key_exchange_group()
                .unwrap()
                .name(),
            expected
        );
        assert_eq!(
            client.get_ref().1.peer_certificates().unwrap(),
            [leaf.clone()]
        );
        assert_eq!(client.get_ref().1.alpn_protocol(), Some(alpn));
    }
}
