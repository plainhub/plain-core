use super::*;

#[test]
fn linux_default_data_directory_is_fixed_for_all_users() {
    assert_eq!(
        default_data_directory("linux"),
        PathBuf::from("/var/lib/plainapp")
    );
}

#[test]
fn other_operating_systems_preserve_the_home_data_directory() {
    let expected = home_directory()
        .unwrap_or_else(std::env::temp_dir)
        .join(".plainapp/data");
    for os in ["macos", "windows"] {
        assert_eq!(default_data_directory(os), expected);
    }
}

#[test]
fn explicit_roots_do_not_change_process_configuration() {
    let before = std::env::var_os("PLAINAPP_DATA_DIR");
    for name in ["first", "second"] {
        let root = std::env::temp_dir().join(name);
        let paths =
            AppPaths::detect_with_directories(Some(root.join("data")), Some(root.join("cache")))
                .unwrap();
        assert_eq!(paths.data_dir, root.join("data"));
        assert_eq!(paths.cache_dir, root.join("cache"));
    }
    assert_eq!(std::env::var_os("PLAINAPP_DATA_DIR"), before);
}
