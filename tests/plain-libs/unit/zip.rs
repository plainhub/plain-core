use super::*;
use std::io::{Cursor, Read, Write};
#[test]
fn archive_entries_keep_windows_and_parent_path_safety_on_every_host() {
    let cases = [
        ("safe/file.txt", Some("safe/file.txt")),
        ("a/../file.txt", Some("file.txt")),
        ("../secret", None),
        ("a/../../secret", None),
        (r"b\C:\secret", None),
        (r"\\?\C:\a/../secret", None),
        ("C:/safe.txt", Some("safe.txt")),
        ("c:d:file.txt", Some("file.txt")),
        (r"\\server\share\safe.txt", Some("safe.txt")),
    ];
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, _) in cases {
        writer
            .start_file(
                name,
                write::SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )
            .unwrap();
        writer.write_all(b"payload").unwrap();
    }
    let mut archive = ZipArchive::new(writer.finish().unwrap()).unwrap();
    for (index, (name, expected)) in cases.into_iter().enumerate() {
        let file = archive.by_index(index).unwrap();
        assert_eq!(file.name().unwrap(), name);
        assert_eq!(
            file.enclosed_name(),
            expected.map(std::path::PathBuf::from),
            "{name}"
        );
    }
}
#[test]
fn stored_and_deflated_entries_keep_bytes_crc_and_metadata() {
    for method in [CompressionMethod::Stored, CompressionMethod::Deflated] {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        let options = write::SimpleFileOptions::default()
            .compression_method(method)
            .unix_permissions(0o640);
        writer.start_file("data.txt", options).unwrap();
        writer
            .write_all(b"repeated payload repeated payload")
            .unwrap();
        let bytes = writer.finish().unwrap().into_inner();
        let mut archive = ZipArchive::new(Cursor::new(&bytes)).unwrap();
        let mut file = archive.by_name("data.txt").unwrap();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        assert_eq!(data, b"repeated payload repeated payload");
        assert_eq!(file.unix_mode().unwrap() & 0o777, 0o640);
        if method == CompressionMethod::Stored {
            let mut bad = bytes.clone();
            let offset = bad
                .windows(16)
                .position(|w| w == b"repeated payload")
                .unwrap();
            bad[offset] ^= 1;
            let mut bad = ZipArchive::new(Cursor::new(bad)).unwrap();
            assert!(
                bad.by_index(0)
                    .unwrap()
                    .read_to_end(&mut Vec::new())
                    .is_err()
            );
        }
        for size in [0, 1, 4, bytes.len() / 2] {
            assert!(ZipArchive::new(Cursor::new(&bytes[..size])).is_err());
        }
    }
}
#[cfg(windows)]
#[test]
fn windows_reserved_names_streams_and_trailing_aliases_stay_rejected() {
    for name in [
        "CON.txt",
        "a/NUL",
        "file:Zone.Identifier",
        "bad.exe.",
        "bad ",
        "COM¹.txt",
    ] {
        assert!(path::enclosed_name(name).is_none(), "{name}");
    }
}

#[test]
fn zip64_headers_store_little_endian_sizes_crc_and_leap_day() {
    let date = DateTime::from_date_and_time(2000, 2, 29, 12, 30, 0).unwrap();
    assert!(DateTime::from_date_and_time(2100, 2, 29, 0, 0, 0).is_err());
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let options = write::SimpleFileOptions::default()
        .compression_method(CompressionMethod::Stored)
        .last_modified_time(date)
        .large_file(true);
    writer.start_file("x", options).unwrap();
    writer.write_all(b"123456789").unwrap();
    let bytes = writer.finish().unwrap().into_inner();
    assert_eq!(&bytes[..4], b"PK\x03\x04");
    assert_eq!(&bytes[14..18], &0xcbf43926u32.to_le_bytes());
    assert_eq!(&bytes[18..26], &[0xff; 8]);
    assert_eq!(&bytes[30..35], b"x\x01\x00\x10\x00");
    assert_eq!(&bytes[35..43], &9u64.to_le_bytes());
    assert_eq!(&bytes[43..51], &9u64.to_le_bytes());
    assert!(ZipArchive::new(Cursor::new(&bytes[..bytes.len() - 1])).is_err());
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut entry = archive.by_name("x").unwrap();
    assert_eq!(entry.last_modified(), Some(date));
    let mut data = Vec::new();
    entry.read_to_end(&mut data).unwrap();
    assert_eq!(data, b"123456789");
}

#[test]
fn zip64_directory_checks_the_extensible_sector_against_the_locator() {
    let mut bytes = b"PK\x06\x06".to_vec();
    bytes.extend_from_slice(&47u64.to_le_bytes());
    bytes.extend_from_slice(&[45, 0, 45, 0]);
    bytes.extend_from_slice(&[0; 40]);
    bytes.extend_from_slice(b"abc");
    bytes.extend_from_slice(b"PK\x06\x07");
    bytes.extend_from_slice(&[0; 12]);
    bytes.extend_from_slice(&1u32.to_le_bytes());
    bytes.extend_from_slice(b"PK\x05\x06");
    bytes.extend_from_slice(&[0; 4]);
    bytes.extend_from_slice(&[0xff; 12]);
    bytes.extend_from_slice(&[0; 2]);
    assert!(ZipArchive::new(Cursor::new(&bytes)).unwrap().is_empty());
    bytes[4] = 48;
    assert!(ZipArchive::new(Cursor::new(bytes)).is_err());
}
