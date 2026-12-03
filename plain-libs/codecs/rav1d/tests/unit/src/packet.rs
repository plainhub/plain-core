use super::*;

#[test]
fn tile_views_share_input_and_survive_dropping_siblings() {
    let mut bytes = Vec::with_capacity(1024);
    bytes.extend(0..16);
    let start = bytes.as_ptr();
    let mut packet = Packet::new(bytes);
    packet.advance(2);
    packet.truncate(8);
    let (first, rest) = packet.split_at(3);
    assert_eq!(first.as_ptr(), start.wrapping_add(2));
    assert_eq!(&*first, &[2, 3, 4]);
    drop(first);
    assert_eq!(rest.as_ptr(), start.wrapping_add(5));
    assert_eq!(&*rest, &[5, 6, 7, 8, 9]);
}
