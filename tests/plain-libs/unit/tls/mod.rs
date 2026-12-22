use super::*;

fn tmp_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!(
        "plain-rs-tls-{tag}-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn generates_then_reloads() {
    let dir = tmp_dir("gen");
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let sans = vec!["localhost".to_string(), "127.0.0.1".to_string()];

    let (c1, k1) = ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    assert!(c1.starts_with(b"-----BEGIN CERTIFICATE-----"));
    assert!(k1.starts_with(b"-----BEGIN PRIVATE KEY-----"));
    assert!(cert.exists() && key.exists());

    // Second call must load from disk, not regenerate.
    let (c2, k2) = ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    assert_eq!(c1, c2);
    assert_eq!(k1, k2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn regenerates_when_one_file_missing() {
    let dir = tmp_dir("partial");
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let sans = vec!["plainapp.local".to_string()];
    let (c1, _) = ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    std::fs::remove_file(&key).unwrap();
    let (c2, _) = ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    // Fresh pair — cert differs from the previous generation.
    assert_ne!(c1, c2);
    assert!(key.exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn pem_wraps_after_64_characters_and_preserves_line_endings() {
    let bytes = [0; 49];
    for newline in ["\n", "\r\n"] {
        let expected = [
            "-----BEGIN CERTIFICATE-----",
            "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
            "AA==",
            "-----END CERTIFICATE-----",
            "",
        ]
        .join(newline);
        assert_eq!(
            pem(b"CERTIFICATE", &bytes, newline.as_bytes()),
            expected.as_bytes()
        );
    }
}

#[cfg(unix)]
#[test]
fn private_key_is_owner_only_on_unix() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tmp_dir("mode");
    let cert = dir.join("cert.pem");
    let key = dir.join("key.pem");
    let sans = vec!["localhost".to_string()];
    ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    let mode = std::fs::metadata(&key).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "generated key mode {mode:o}");

    // Keys created by older versions with default permissions are tightened.
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
    ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    let mode = std::fs::metadata(&key).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "existing key mode {mode:o}");

    // Regeneration when the certificate is missing replaces a loose key.
    std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::remove_file(&cert).unwrap();
    ensure_self_signed_pem(&cert, &key, &sans).unwrap();
    let mode = std::fs::metadata(&key).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600, "regenerated key mode {mode:o}");
    std::fs::remove_dir_all(&dir).unwrap();
}
