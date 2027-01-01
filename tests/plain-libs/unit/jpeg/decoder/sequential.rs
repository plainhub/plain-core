use super::*;
use std::io::BufReader;

// End of the first entropy row of a 4032 x 3024 CC0 photograph. The
// FF 00 sequence belongs to the image, only FF D0 ends the row.
const END: &[u8] = &[
    0xd2, 0xf0, 0x00, 0xc0, 0x24, 0xe3, 0x1c, 0x64, 0xff, 0x00, 0x9e, 0xd4, 0xe3, 0xb8, 0x9e, 0xc7,
    0xff, 0xd0,
];

#[test]
fn preserve_stuffed_bytes_and_stop_at_the_restart_boundary() {
    for capacity in 1..=END.len() {
        let mut input = BufReader::with_capacity(capacity, END.chain(END));
        let mut buf = Vec::new();
        assert_eq!(
            read_interval(&mut input, &mut buf, END.len()).unwrap(),
            Marker::RST(0)
        );
        assert_eq!(buf, END);
        buf.clear();
        assert_eq!(
            read_interval(&mut input, &mut buf, END.len()).unwrap(),
            Marker::RST(0)
        );
        assert_eq!(buf, END);
    }
}

#[test]
fn reject_a_truncated_marker_or_excess_row_data() {
    let mut buf = Vec::new();
    let mut truncated = &END[..END.len() - 1];
    assert!(read_interval(&mut truncated, &mut buf, 1024).is_err());
    buf.clear();
    let mut bytes = END;
    assert!(read_interval(&mut bytes, &mut buf, 7).is_err());
    assert_eq!(buf.len(), 7);
}

#[test]
fn bulk_reader_stops_at_each_marker_alignment_and_preserves_trailing_input() {
    for skip in 0..16 {
        let mut scan = END[skip..END.len() - 2].to_vec();
        scan.extend_from_slice(&END[..END.len() - 2]);
        scan.extend_from_slice(&[0xff, 0xff, 0xd9]);
        let mut input = scan.as_slice().chain(END);
        let mut bytes = vec![7];
        assert_eq!(
            read_interval(&mut input, &mut bytes, 1024).unwrap(),
            Marker::EOI
        );
        assert_eq!(&bytes[1..], scan);
        assert_eq!(input.fill_buf().unwrap(), END);
    }
}
