use super::*;
use crate::infrastructure::db::MediaFileMetadata;
use plain_libs::ai_image_search::embedding::{Engine, ImageEncoder, ImageSource};
use std::path::Path;
use std::time::{Duration, Instant};

#[cfg(unix)]
fn cpu_micros() -> i64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: A successful getrusage call initializes the output structure.
    let usage = unsafe {
        assert_eq!(libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr()), 0);
        usage.assume_init()
    };
    let micros = |t: libc::timeval| t.tv_sec as i64 * 1_000_000 + t.tv_usec as i64;
    micros(usage.ru_utime) + micros(usage.ru_stime)
}

#[derive(Default)]
struct Timings {
    prepared: usize,
    prepare: Duration,
    groups: Vec<Duration>,
    release: Duration,
}

struct TimedEncoder {
    engine: Engine,
    timings: Mutex<Timings>,
}

impl ImageEncoder for TimedEncoder {
    fn image(&self, path: &Path) -> Result<Option<Vec<f32>>, String> {
        self.engine.image(path)
    }
    fn image_reader(&self, source: &mut dyn ImageSource) -> Result<Option<Vec<f32>>, String> {
        self.engine.image_reader(source)
    }
    fn prepare_image(&self, path: &Path) -> Result<Option<Vec<f32>>, String> {
        let start = Instant::now();
        let result = self.engine.prepare_image(path);
        let mut timings = self.timings.lock().unwrap();
        timings.prepare += start.elapsed();
        timings.prepared += 1;
        result
    }
    fn encode_images(&self, inputs: Vec<Vec<f32>>) -> Result<Vec<Vec<f32>>, String> {
        let start = Instant::now();
        let result = self.engine.encode_images(inputs);
        self.timings.lock().unwrap().groups.push(start.elapsed());
        result
    }
    fn release(&self) {
        let start = Instant::now();
        self.engine.release();
        self.timings.lock().unwrap().release += start.elapsed();
    }
}

fn catalog(dir: &Path) -> (Arc<Db>, Arc<ImageIndex>) {
    let db = Arc::new(Db::open(&dir.join("catalog.db")).unwrap());
    let host = Arc::new(Host::default());
    let service = Arc::new(ImageIndex::new(
        db.clone(),
        host.clone(),
        tokio::sync::broadcast::channel(16).0,
        Arc::new(crate::infrastructure::host::resources::NativeResources::new(host)),
        dir.join("cache"),
    ));
    service.use_native_catalog_for_test();
    (db, service)
}

fn metadata(path: &Path, width: u32, height: u32) -> MediaFileMetadata {
    MediaFileMetadata {
        data_type: crate::features::enums::DataType::Image,
        path: path.to_str().unwrap().into(),
        title: String::new(),
        artist: String::new(),
        album: String::new(),
        album_artist: String::new(),
        bucket_id: String::new(),
        size_bytes: std::fs::metadata(path).unwrap().len() as i64,
        duration_ms: 0,
        width: width as i32,
        height: height as i32,
        rotation: 0,
        taken_at: None,
        created_at: "2026-01-01T00:00:00Z".into(),
        updated_at: "2026-01-01T00:00:00Z".into(),
    }
}

fn vectors(db: &Db) -> Vec<u8> {
    db.with_conn(|c| {
        let mut stmt = c
            .prepare("SELECT embedding FROM image_embeddings ORDER BY path")
            .unwrap();
        stmt.query_map([], |r| r.get::<_, Vec<u8>>(0))
            .unwrap()
            .flat_map(|row| {
                let bytes = row.unwrap();
                assert_eq!(bytes.len(), 768 * 4);
                bytes
            })
            .collect()
    })
}

#[tokio::test]
#[ignore = "manual indexing benchmark with PLAIN_TEST_SIGLIP2_PACKAGE"]
async fn benchmark_image_index_throughput() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let (db, service) = catalog(directory.path());
    let mut files = Vec::new();
    for i in 0..12 {
        let (w, h, ext) = [(640, 480, "jpg"), (1920, 1080, "png"), (4000, 3000, "jpg")][i % 3];
        let path = directory.path().join(format!("image-{i:02}.{ext}"));
        plain_libs::image::RgbImage::from_fn(w, h, |x, y| {
            plain_libs::image::Rgb([
                (x / 4 + y / 3 + i as u32 * 17) as u8,
                (x / 7 + y / 8) as u8,
                ((x ^ y) / 4) as u8,
            ])
        })
        .save(&path)
        .unwrap();
        files.push(metadata(&path, w, h));
    }
    let rows = db.record_media_files(&files).unwrap();
    assert_eq!(rows.len(), files.len());
    let source = std::env::var_os("PLAIN_TEST_SIGLIP2_PACKAGE").unwrap();
    let start = Instant::now();
    let engine = Engine::open(
        source.into(),
        crate::features::services::images::default_model::manifest(),
    )
    .unwrap();
    eprintln!("model_open_us={}", start.elapsed().as_micros());
    let encoder = Arc::new(TimedEncoder {
        engine,
        timings: Mutex::default(),
    });
    service.set_encoder(Some(encoder.clone()));
    let mut expected = None;
    for (label, n) in [
        ("initial", 12),
        ("repeat", 0),
        ("incremental", 1),
        ("rebuild", 12),
    ] {
        if label == "incremental" {
            assert_eq!(
                service.remove(std::slice::from_ref(&rows[0].id)).unwrap(),
                1
            );
        }
        #[cfg(unix)]
        let cpu = cpu_micros();
        let start = Instant::now();
        service.start(label == "rebuild").unwrap();
        service.wait_until_idle().await;
        let elapsed = start.elapsed();
        #[cfg(unix)]
        eprintln!("cpu_us={}", cpu_micros() - cpu);
        let t = std::mem::take(&mut *encoder.timings.lock().unwrap());
        let status = service.status();
        assert!(status.error_message.is_empty(), "{}", status.error_message);
        assert_eq!(
            (
                status.total_images,
                status.indexed_images,
                status.skipped_images
            ),
            (12, 12, 0)
        );
        assert_eq!(t.prepared, n);
        let bytes = vectors(&db);
        assert_eq!(bytes.len(), 12 * 768 * 4);
        assert_eq!(&bytes, expected.get_or_insert_with(|| bytes.clone()));
        let digest = plain_libs::crypto::hash::sha256_reader(bytes.as_slice()).unwrap();
        eprintln!(
            "index {label} {n} {} {} {} {} {} {digest}",
            elapsed.as_micros(),
            t.prepare.as_micros(),
            t.groups.iter().sum::<Duration>().as_micros(),
            t.groups.first().copied().unwrap_or_default().as_micros(),
            t.release.as_micros()
        );
    }
}

#[tokio::test]
#[ignore = "manual benchmark of a fully indexed catalog"]
async fn benchmark_cached_image_scan() {
    let directory = plain_libs::temporary::tempdir().unwrap();
    let (db, service) = catalog(directory.path());
    db.with_conn(|c| {
        c.execute_batch(
            "INSERT INTO volumes(id,identity,path,is_available) VALUES('fixture','fixture','/fixture',1);
             WITH RECURSIVE ids(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM ids WHERE i<50000)
             INSERT INTO files(id,volume_id,path,file_name,kind,updated_at)
             SELECT printf('cached-%08d',i),'fixture',i||'.jpg',i||'.jpg','IMAGE','2026-01-01T00:00:00Z' FROM ids;
             INSERT INTO image_embeddings SELECT id,'/fixture/'||path,zeroblob(3072) FROM files WHERE kind='IMAGE'",
        )
    }).unwrap();
    for _ in 0..5 {
        #[cfg(unix)]
        let cpu = cpu_micros();
        let start = Instant::now();
        service.start(false).unwrap();
        service.wait_until_idle().await;
        let elapsed = start.elapsed();
        #[cfg(unix)]
        eprintln!("cpu_us={}", cpu_micros() - cpu);
        let status = service.status();
        assert!(status.error_message.is_empty(), "{}", status.error_message);
        assert_eq!((status.total_images, status.indexed_images), (50000, 50000));
        eprintln!("cached_scan_us={}", elapsed.as_micros());
    }
}
