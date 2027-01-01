use super::*;
use crate::jpeg::Decoder;
use std::cell::Cell;

thread_local! {
    pub(super) static VERIFIED: Cell<usize> = const { Cell::new(0) };
    pub(super) static BREAK_JOIN: Cell<bool> = const { Cell::new(false) };
}

#[test]
#[ignore = "set PLAIN_JPEG_DIR to large sequential JPEG originals, run on a multicore machine"]
fn real_jpegs_match_streaming_and_reject_wrong_boundary() {
    let dir = std::env::var_os("PLAIN_JPEG_DIR").unwrap();
    let mut files = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|p| {
            p.extension().is_some_and(|ext| {
                ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg")
            })
        })
        .collect::<Vec<_>>();
    files.sort();
    let mut verified = 0;
    for (i, path) in files.iter().enumerate() {
        let bytes = std::fs::read(path).unwrap();
        let decode = || {
            let mut decoder = Decoder::new(bytes.as_slice());
            decoder.read_info().unwrap();
            let info = decoder.info().unwrap();
            let (w, h) = crate::media::thumbnail_limits::short_edge_size(
                info.width.into(),
                info.height.into(),
                1024,
                2048,
            );
            decoder.scale(w as u16, h as u16).unwrap();
            decoder.decode().unwrap()
        };
        let reference = {
            let _guard = SCRATCH.lock().unwrap();
            decode()
        };
        VERIFIED.set(0);
        assert!(reference == decode(), "pixel mismatch at photo {i}");
        if VERIFIED.get() == 0 {
            continue;
        }
        verified += 1;
        BREAK_JOIN.set(true);
        VERIFIED.set(0);
        let retry = decode();
        BREAK_JOIN.set(false);
        assert_eq!(VERIFIED.get(), 0);
        assert!(reference == retry, "fallback mismatch at photo {i}");
    }
    println!(
        "{} originals, {verified} verified parallel scans and forced retries",
        files.len()
    );
    assert!(verified > 0);
}

#[test]
fn independent_scan_segments_run_on_distinct_threads() {
    let _guard = SCRATCH.lock().unwrap();
    let parts = threading::batch_parts();
    let mut ids = vec![None; parts];
    threading::for_each_scan_part(ids.iter_mut(), |slot| {
        *slot = Some(std::thread::current().id());
    });
    let distinct: std::collections::HashSet<_> = ids.into_iter().flatten().collect();
    assert_eq!(distinct.len(), parts);
    assert!(distinct.contains(&std::thread::current().id()));
}
