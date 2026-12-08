use super::*;

#[test]
fn windows_extended_paths_use_the_same_frame_as_volume_roots() {
    assert_eq!(
        normalize_windows(r"\\?\C:\folder\file.txt"),
        "C:/folder/file.txt"
    );
    assert_eq!(
        normalize_windows(r"\\?\UNC\server\share\file.txt"),
        "//server/share/file.txt"
    );
    assert_eq!(
        normalize_windows(r"C:\folder\file.txt"),
        "C:/folder/file.txt"
    );
}

#[test]
fn keeps_drive_and_share_roots_and_accepts_already_normalized_paths() {
    for (native, expected) in [
        (r"\\?\C:\", "C:/"),
        (r"\\?\UNC\host\share\", "//host/share/"),
        (r"\\host\share\", "//host/share/"),
        ("//?/UNC/host/share/", "//host/share/"),
        ("D:/mounted/data/", "D:/mounted/data/"),
    ] {
        assert_eq!(normalize_windows(native), expected);
        assert_eq!(normalize_windows(expected), expected);
    }
}

#[test]
fn drive_relative_paths_do_not_become_drive_roots() {
    assert_eq!(index_text("C:"), "C:");
    assert_eq!(index_text("C:relative.txt"), "C:relative.txt");
}

#[cfg(unix)]
#[test]
fn unix_backslashes_stay_part_of_the_file_name() {
    assert_eq!(index_text(r"/fixture/a\b"), r"/fixture/a\b");
}
