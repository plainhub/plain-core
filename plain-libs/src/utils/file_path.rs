use std::path::Path;

/// Convert a Windows path to the spelling used in wire messages and path comparisons.
/// Keep the original Path for OS calls, especially for extended-length paths.
pub fn normalize_windows(path: &str) -> String {
    let path = path.replace('\\', "/");
    if let Some(unc) = path.strip_prefix("//?/UNC/") {
        format!("//{unc}")
    } else if let Some(path) = path.strip_prefix("//?/") {
        path.to_owned()
    } else {
        path
    }
}

pub fn display(path: &Path) -> String {
    let path = path.to_string_lossy();
    if cfg!(windows) {
        normalize_windows(&path)
    } else {
        path.into_owned()
    }
}

/// Normalize Windows spellings even in cross-platform index fixtures, without
/// treating a backslash inside an absolute Unix file name as a separator.
pub fn index_text(path: &str) -> String {
    if cfg!(windows)
        || matches!(
            path.as_bytes(),
            [b'A'..=b'Z' | b'a'..=b'z', b':', b'\\' | b'/', ..]
        )
        || path.starts_with(r"\\")
        || path.starts_with("//?/")
    {
        normalize_windows(path)
    } else {
        path.to_owned()
    }
}

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/utils/file_path.rs"]
mod tests;
