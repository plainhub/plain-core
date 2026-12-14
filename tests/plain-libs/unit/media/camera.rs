use super::*;

#[test]
fn quarter_turns_fill_the_frame_without_padding() {
    let mut frame = YuvFrame::black(WIDTH, HEIGHT);
    frame.u.fill(128);
    frame.v.fill(128);
    for (y, row) in frame.y.chunks_exact_mut(WIDTH).enumerate() {
        row[430..850].fill(if y < HEIGHT / 2 { 235 } else { 90 });
    }
    for turns in 0..4 {
        let rgb = oriented_rgb(&frame, turns);
        let pixel = |x: usize, y: usize| rgb[(y * WIDTH + x) * 3];
        if turns % 2 == 0 {
            assert_eq!(pixel(0, 0), 0u8);
            assert_eq!(pixel(WIDTH / 2, 0) > 200, turns == 0);
        } else {
            assert!(rgb.iter().all(|v| *v > 60));
            assert_eq!(pixel(0, 0) > 200, turns == 3);
            assert_eq!(pixel(WIDTH - 1, 0) > 200, turns == 1);
        }
    }
}

#[test]
fn rejects_missing_picture_and_truncated_parameter_sets() {
    for data in [
        &[0, 0, 1, 0x67][..],
        &[0, 0, 0, 1, 0x68],
        &[0, 0, 1, 0x09, 0xf0],
        &[0, 0, 1, 0x65, 0x80],
    ] {
        assert!(CameraDecoder::default().decode(data, true, 0).is_err());
    }
}

#[test]
fn decodes_key_and_delta_frames_across_lens_changes() {
    let key = include_bytes!("camera-key.h264");
    let delta = include_bytes!("camera-delta.h264");
    let mut decoder = CameraDecoder::default();
    assert!(decoder.decode(delta, false, 0).is_err());
    for turns in [0, 1] {
        let rgb = decoder.decode(key, true, turns).unwrap();
        assert_eq!(rgb.len(), WIDTH * HEIGHT * 3);
        assert!(rgb[0] > 220 && rgb[1] < 25 && rgb[2] < 25);
        assert_eq!(decoder.decode(delta, false, turns).unwrap(), rgb);
    }
}
