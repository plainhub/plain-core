use super::*;
use std::mem::{offset_of, size_of};

// Media Foundation slots and signatures from windows 0.57.0, including inherited COM methods.
macro_rules! check_method {
    ($table:ident, $field:ident, $slot:literal, ($($arg:ty),*) -> $ret:ty) => {
        const _: () = assert!(offset_of!($table, $field) == $slot * size_of::<usize>());
        const _: fn(&$table) -> unsafe extern "system" fn($($arg),*) -> $ret = |table| table.$field;
    };
}

const _: fn(Raw) -> *mut std::ffi::c_void = |ptr| ptr;
const _: fn(Status) -> i32 = |status| status;
const _: () = assert!(size_of::<Guid>() == 16);
check_method!(Unknown, release, 2, (Raw) -> u32);
check_method!(Attributes, get_u32, 7, (Raw, *const Guid, *mut u32) -> Status);
check_method!(Attributes, get_u64, 8, (Raw, *const Guid, *mut u64) -> Status);
check_method!(Attributes, get_guid, 10, (Raw, *const Guid, *mut Guid) -> Status);
check_method!(Attributes, set_u32, 21, (Raw, *const Guid, u32) -> Status);
check_method!(Attributes, set_u64, 22, (Raw, *const Guid, u64) -> Status);
check_method!(Attributes, set_guid, 24, (Raw, *const Guid, *const Guid) -> Status);
check_method!(MediaSource, descriptor, 8, (Raw, *mut Raw) -> Status);
check_method!(Descriptor, stream_count, 33, (Raw, *mut u32) -> Status);
check_method!(Reader, select, 4, (Raw, u32, i32) -> Status);
check_method!(Reader, native_media_type, 5, (Raw, u32, u32, *mut Raw) -> Status);
check_method!(Reader, current_media_type, 6, (Raw, u32, *mut Raw) -> Status);
check_method!(Reader, set_media_type, 7, (Raw, u32, *const u32, Raw) -> Status);
check_method!(Reader, read_sample, 9, (Raw, u32, u32, *mut u32, *mut u32, *mut i64, *mut Raw) -> Status);
check_method!(Reader, stream_service, 11, (Raw, u32, *const Guid, *const Guid, *mut Raw) -> Status);
check_method!(Writer, add_stream, 3, (Raw, Raw, *mut u32) -> Status);
check_method!(Writer, set_input, 4, (Raw, u32, Raw, Raw) -> Status);
check_method!(Writer, begin, 5, (Raw) -> Status);
check_method!(Writer, write_sample, 6, (Raw, u32, Raw) -> Status);
check_method!(Writer, send_tick, 7, (Raw, u32, i64) -> Status);
check_method!(Writer, finish, 11, (Raw) -> Status);

#[test]
fn media_source_guid_matches_native_byte_layout() {
    let guid = MEDIA_SOURCE_IID;
    assert_eq!(guid.data1, 0x279a808d);
    assert_eq!(guid.data2, 0xaec7);
    assert_eq!(guid.data3, 0x40c8);
    assert_eq!(guid.data4, [0x9c, 0x6b, 0xa6, 0xb4, 0x92, 0xc7, 0x8a, 0x66]);
}
