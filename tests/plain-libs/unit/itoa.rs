use super::*;
#[test]
fn full_width_integer_formatting_matches_decimal_contract() {
    let mut buffer = Buffer::new();
    for value in [
        i128::MIN,
        i128::MAX,
        i64::MIN as i128,
        -1,
        0,
        1,
        999999999999999999,
    ] {
        assert_eq!(buffer.format(value), value.to_string());
    }
    for value in [0, 1, u64::MAX as u128, u128::MAX] {
        assert_eq!(buffer.format(value), value.to_string());
    }
}

#[test]
fn reused_buffer_formats_each_integer_width_without_stale_digits() {
    let mut buf = Buffer::new();
    macro_rules! check {
        ($($ty:ty),+) => {$(
            for n in [<$ty>::MAX, 0, <$ty>::MIN, 9, 10, 99, 100] {
                assert_eq!(buf.format(n), n.to_string());
            }
        )+};
    }
    check!(
        i8, u8, i16, u16, i32, u32, i64, u64, i128, u128, isize, usize
    );
}
