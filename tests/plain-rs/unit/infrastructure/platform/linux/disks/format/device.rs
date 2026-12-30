use super::*;

#[test]
fn loop_config_matches_linux_layout_and_clears_unused_fields() {
    assert_eq!(size_of::<LoopInfo>(), 232);
    assert_eq!(size_of::<LoopConfig>(), 304);
    assert_eq!(std::mem::offset_of!(LoopInfo, flags), 52);
    assert_eq!(std::mem::offset_of!(LoopConfig, info), 8);
    for flags in [0, LO_FLAGS_AUTOCLEAR] {
        let info = LoopInfo::new(flags);
        assert_eq!(info.flags, flags);
        assert_eq!(info.offset, 0);
        assert_eq!(info.size_limit, 0);
        assert_eq!(info.file_name, [0; 64]);
        assert_eq!(info.crypt_name, [0; 64]);
        assert_eq!(info.encrypt_key, [0; 32]);
        assert_eq!(info.init, [0; 2]);
    }
}
