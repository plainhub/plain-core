use super::*;

#[test]
fn decodes_each_amr_mode_and_rejects_short_frames() {
    for (wide, sizes, samples) in [
        (false, &[12, 13, 15, 17, 19, 20, 26, 31, 5][..], 160),
        (true, &[17, 23, 32, 36, 40, 46, 50, 58, 60, 5][..], 320),
    ] {
        let mut speech = Speech::new(wide);
        let mut packet = Vec::new();
        for (mode, &size) in sizes.iter().enumerate() {
            let mut frame = vec![0; size + 1];
            frame[0] = (mode as u8) << 3 | 4;
            let err = speech.convert(&frame[..size], |_| panic!()).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::InvalidData);
            packet.extend(frame);
        }
        packet.push(15 << 3);
        let mut packets = 0;
        let mut write = |data: &[u8]| {
            assert!(!data.is_empty());
            packets += 1;
            Ok(())
        };
        let count = speech.convert(&packet, &mut write).unwrap();
        assert_eq!(count, (sizes.len() + 1) * samples);
        speech.finish(write).unwrap();
        assert_eq!(packets, count.div_ceil(1024) + 1);
    }
}
