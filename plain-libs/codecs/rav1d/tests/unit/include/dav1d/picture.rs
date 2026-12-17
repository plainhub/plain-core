use super::*;

#[test]
fn aligned_planes_reenter_the_pool_only_after_the_last_reference() {
    let pool = Arc::new(PicturePool::default());
    let frame = Arc::new(Rav1dPictureData::new(&pool, [16384, 4096], [128, 64]));
    let shared = frame.clone();
    let start = frame.data[0].as_strided_ptr::<BitDepth8>();
    for (plane, offset) in frame.data.iter().zip([0, 16384, 20480]) {
        let addr = plane.as_strided_ptr::<BitDepth8>() as usize;
        assert_eq!(addr % RAV1D_PICTURE_ALIGNMENT, 0);
        assert_eq!(addr, start as usize + offset);
    }
    drop(frame);
    assert!(pool
        .0
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .is_empty());
    drop(shared);
    assert_eq!(
        pool.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len(),
        1
    );
    let mono = Rav1dPictureData::new(&pool, [16384, 0], [128, 0]);
    assert_eq!(mono.data[0].as_strided_ptr::<BitDepth8>(), start);
    assert!(mono.data[1..].iter().all(|p| p.byte_len() == 0));
}
