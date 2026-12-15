use super::*;

#[test]
fn queued_stereo_continues_while_the_network_writer_holds_the_lock() {
    let mut buffer = PlaybackBuffer::new();
    let packet = [1, 0, 2, 0].repeat(192);
    buffer.enqueue(&packet.repeat(15));
    let mut out = [0; 192 * PCM_CHANNELS];
    buffer.render(&mut out);
    let mut writer = buffer.incoming.lock().unwrap();
    writer.push(&[3, 0, 4, 0].repeat(192));
    for _ in 0..14 {
        out.fill(0);
        buffer.render(&mut out);
        assert!(out.chunks_exact(2).all(|pair| pair == [1, 2]));
    }
    drop(writer);
    buffer.render(&mut out);
    assert!(out.chunks_exact(2).all(|pair| pair == [3, 4]));
    assert_eq!(buffer.stats(), (0, 0));
}

#[test]
fn combined_queue_keeps_latest_audio_without_growing() {
    let mut buffer = PlaybackBuffer::new();
    buffer.enqueue(&[1, 0, 2, 0].repeat(START_FRAMES));
    let mut out = [0; 192 * PCM_CHANNELS];
    buffer.render(&mut out);
    buffer.enqueue(&[3, 0, 4, 0].repeat(CAPACITY_FRAMES + 10));
    buffer.render(&mut out);
    assert!(out.chunks_exact(2).all(|pair| pair == [3, 4]));
    assert_eq!(buffer.stats(), (0, (START_FRAMES - 192 + 10) as u64));
    assert_eq!(
        buffer.ready.lock().unwrap().frames.capacity(),
        CAPACITY_FRAMES
    );
}

#[test]
fn mi9_callbacks_preserve_every_frame_across_packet_boundaries_and_contention() {
    const BURST: usize = 96;
    const PACKET: usize = 512;
    let mut buffer = PlaybackBuffer::new();
    let mut out = [0; BURST * PCM_CHANNELS];
    let mut sent = 0;
    let mut played = 0;
    let mut conflicts = 0;
    let stereo = |index: usize| {
        let left = (index % 30_000 + 1) as i16;
        [left, -left]
    };
    // Reproduce 48 kHz Mac packets and 2 ms Mi 9 callbacks without a wall clock.
    for tick in 0..1000 {
        let mut writer = None;
        if sent < START_FRAMES + tick * BURST {
            let packet: Vec<_> = (sent..sent + PACKET)
                .flat_map(stereo)
                .flat_map(i16::to_le_bytes)
                .collect();
            if tick >= 6 && (sent / PACKET).is_multiple_of(3) {
                let mut guard = buffer.incoming.lock().unwrap();
                guard.push(&packet);
                writer = Some(guard);
                conflicts += 1;
            } else {
                buffer.enqueue(&packet);
            }
            sent += PACKET;
        }
        out.fill(0);
        buffer.render(&mut out);
        drop(writer);
        if tick < 5 {
            assert_eq!(out, [0; BURST * PCM_CHANNELS]);
            continue;
        }
        for pair in out.chunks_exact(2) {
            assert_eq!(pair, stereo(played), "callback {tick}, frame {played}");
            played += 1;
        }
    }
    assert!(conflicts >= 60);
    assert_eq!(played, 995 * BURST);
    assert_eq!(buffer.stats(), (0, 0));
    for queue in [&buffer.incoming, &buffer.ready] {
        assert_eq!(queue.lock().unwrap().frames.capacity(), CAPACITY_FRAMES);
    }
}

#[test]
fn wrapped_queue_copies_both_slices_before_padding_an_underrun() {
    let mut buffer = PlaybackBuffer::new();
    buffer.enqueue(&[1, 0, 2, 0].repeat(CAPACITY_FRAMES));
    buffer.render(&mut vec![0; (CAPACITY_FRAMES - 17) * PCM_CHANNELS]);
    buffer.enqueue(&[3, 0, 4, 0].repeat(45));
    let mut output = [9; 96 * PCM_CHANNELS];
    buffer.render(&mut output);
    assert!(output[..34].chunks_exact(2).all(|p| p == [1, 2]));
    assert!(output[34..124].chunks_exact(2).all(|p| p == [3, 4]));
    assert!(output[124..].iter().all(|&s| s == 0));
    assert_eq!(buffer.stats(), (1, 0));
}
