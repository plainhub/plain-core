use super::*;
use crate::include::dav1d::headers::{Rav1dFrameHeader, Rav1dSequenceHeader};
use crate::include::dav1d::picture::Rav1dPicture;
use std::mem::{size_of, size_of_val};

// ImageMagick generated this 18x14 red AV1 still. FFmpeg libdav1d supplied the 12-bit samples.
const RED: &[u8] = &[
    0x12, 0x00, 0x0a, 0x09, 0x58, 0x10, 0xe3, 0xad, 0x68, 0x08, 0x68, 0x37, 0x08, 0x32, 0x1a, 0x19,
    0x47, 0x87, 0x86, 0x21, 0x89, 0xa6, 0x9a, 0x66, 0x80, 0x00, 0x00, 0xae, 0xbd, 0xa6, 0x3c, 0x06,
    0xa0, 0xfa, 0xe9, 0xa1, 0xe7, 0xea, 0xef, 0xda, 0x80,
];

pub(super) fn check_storage(frame: &Rav1dPicture) {
    #[cfg(debug_assertions)]
    crate::src::disjoint_mut::tests::CAPTURES.set(0);
    assert_eq!(
        size_of_val(frame.seq_hdr.as_deref().unwrap()),
        size_of::<Rav1dSequenceHeader>()
    );
    assert_eq!(
        size_of_val(frame.frame_hdr.as_deref().unwrap()),
        size_of::<Rav1dFrameHeader>()
    );
}

#[test]
fn still_keeps_one_native_header_per_kind_and_returns_only_visible_samples() {
    let pic = decode(RED.to_vec(), 18 * 14).unwrap();
    assert_eq!((pic.width, pic.height, pic.bit_depth), (18, 14, 12));
    assert_eq!(
        pic.planes,
        [vec![1228; 252], vec![1368; 63], vec![4076; 63]]
    );
    assert!(decode(RED.to_vec(), 18 * 14 - 1).is_err());
    assert!(decode(RED[..RED.len() - 1].to_vec(), 18 * 14).is_err());
}

#[cfg(debug_assertions)]
#[test]
fn output_borrows_each_visible_plane_once() {
    let pic = decode(RED.to_vec(), 18 * 14).unwrap();
    assert_eq!(pic.planes.iter().filter(|p| !p.is_empty()).count(), 3);
    assert_eq!(crate::src::disjoint_mut::tests::CAPTURES.get(), 3);
}

#[test]
fn rejects_invalid_trailing_bits_without_returning_a_partial_picture() {
    let mut packet = RED.to_vec();
    *packet.last_mut().unwrap() |= 1;
    assert!(decode(packet, 18 * 14).is_err());
}

#[test]
fn enforces_pixel_limit_and_stops_after_the_first_visible_frame() {
    assert!(decode(RED.to_vec(), 18 * 14 - 1).is_err());
    let mut packet = RED.to_vec();
    packet.extend_from_slice(&[0xff; 8]);
    let picture = decode(packet, 18 * 14).unwrap();
    assert_eq!(picture.planes[0], vec![1228; 252]);
}
