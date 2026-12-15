use super::{PCM_CHANNELS, PCM_FRAME_BYTES};
use std::{collections::VecDeque, sync::Mutex};

pub(super) const SAMPLE_RATE: i32 = 48_000;

// Buffer network bursts separately from the much smaller AAudio device buffer.
const START_FRAMES: usize = 2_880; // 60 ms
const RECOVERY_FRAMES: usize = 5_760; // 120 ms after an actual underrun
const CAPACITY_FRAMES: usize = 36_000; // 750 ms maximum queued audio

pub(super) struct PlaybackBuffer {
    incoming: Mutex<JitterBuffer>,
    ready: Mutex<JitterBuffer>,
}

impl PlaybackBuffer {
    pub(super) fn new() -> Self {
        Self {
            incoming: Mutex::new(JitterBuffer::new()),
            ready: Mutex::new(JitterBuffer::new()),
        }
    }

    pub(super) fn enqueue(&self, bytes: &[u8]) {
        if let Ok(mut incoming) = self.incoming.lock() {
            incoming.push(bytes);
        }
    }

    pub(super) fn render(&self, output: &mut [i16]) {
        let Ok(mut ready) = self.ready.try_lock() else {
            output.fill(0);
            return;
        };
        // Keep playing queued audio while the network thread is writing the next packet.
        if let Ok(mut incoming) = self.incoming.try_lock()
            && !incoming.frames.is_empty()
        {
            ready.make_room(incoming.frames.len());
            ready.frames.append(&mut incoming.frames);
        }
        ready.render(output);
    }

    pub(super) fn stats(&mut self) -> (u64, u64) {
        let ready = self.ready.get_mut().unwrap();
        (
            ready.underruns,
            ready.dropped_frames + self.incoming.get_mut().unwrap().dropped_frames,
        )
    }
}

struct JitterBuffer {
    frames: VecDeque<[i16; PCM_CHANNELS]>,
    playing: bool,
    pub(super) underruns: u64,
    pub(super) dropped_frames: u64,
}

impl JitterBuffer {
    pub(super) fn new() -> Self {
        Self {
            frames: VecDeque::with_capacity(CAPACITY_FRAMES),
            playing: false,
            underruns: 0,
            dropped_frames: 0,
        }
    }

    fn make_room(&mut self, count: usize) {
        let overflow = (self.frames.len() + count).saturating_sub(CAPACITY_FRAMES);
        self.frames.drain(..overflow);
        self.dropped_frames += overflow as u64;
    }

    pub(super) fn push(&mut self, bytes: &[u8]) {
        let (frames, tail) = bytes.as_chunks::<PCM_FRAME_BYTES>();
        debug_assert!(tail.is_empty());
        let skipped = frames.len().saturating_sub(CAPACITY_FRAMES);
        self.dropped_frames += skipped as u64;
        self.make_room(frames.len() - skipped);
        self.frames.extend(
            frames[skipped..]
                .iter()
                .map(|&[a, b, c, d]| [i16::from_le_bytes([a, b]), i16::from_le_bytes([c, d])]),
        );
    }

    pub(super) fn render(&mut self, output: &mut [i16]) {
        debug_assert!(output.len().is_multiple_of(PCM_CHANNELS));
        let (mut remaining, _) = output.as_chunks_mut::<PCM_CHANNELS>();
        let output_frames = remaining.len();
        let preroll = if self.underruns == 0 {
            START_FRAMES
        } else {
            RECOVERY_FRAMES
        };
        if !self.playing && self.frames.len() < preroll.max(output_frames) {
            output.fill(0);
            return;
        }

        let (first, second) = self.frames.as_slices();
        for slice in [first, second] {
            let count = remaining.len().min(slice.len());
            let (dest, rest) = remaining.split_at_mut(count);
            dest.copy_from_slice(&slice[..count]);
            remaining = rest;
        }
        self.frames.drain(..output_frames - remaining.len());
        remaining.fill([0; PCM_CHANNELS]);
        self.playing = remaining.is_empty();
        if !self.playing {
            self.underruns += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(buffer: &mut JitterBuffer, sample: i16, frames: usize) {
        let [l0, l1] = sample.to_le_bytes();
        let [r0, r1] = (-sample).to_le_bytes();
        buffer.push(&[l0, l1, r0, r1].repeat(frames));
    }

    fn check(output: &[i16], left: i16) {
        assert!(output.chunks_exact(2).all(|frame| frame == [left, -left]));
    }

    #[test]
    fn delivers_a_full_mac_capture_burst_in_order_to_small_callbacks() {
        assert_eq!(SAMPLE_RATE, 48_000);
        let mut buffer = JitterBuffer::new();
        for i in 1..=17 {
            push(&mut buffer, i, 960);
        }
        push(&mut buffer, 18, 64);
        let mut output = [0; 96 * PCM_CHANNELS];
        for i in 0..170 {
            buffer.render(&mut output);
            check(&output, 1 + (i / 10) as i16);
        }
        buffer.render(&mut output);
        check(&output[..64 * PCM_CHANNELS], 18);
        check(&output[64 * PCM_CHANNELS..], 0);
        assert_eq!((buffer.underruns, buffer.dropped_frames), (1, 0));
    }

    #[test]
    fn refills_after_underflow_without_consuming_partial_preroll() {
        let mut buffer = JitterBuffer::new();
        let mut out = [9; 96 * PCM_CHANNELS];
        push(&mut buffer, 3, START_FRAMES - 96);
        buffer.render(&mut out);
        assert_eq!(out, [0; 96 * PCM_CHANNELS]);
        push(&mut buffer, 5, 96);
        for _ in 0..START_FRAMES / 96 - 1 {
            buffer.render(&mut out);
            check(&out, 3);
        }
        buffer.render(&mut out);
        check(&out, 5);
        buffer.render(&mut out);
        assert_eq!(out, [0; 96 * PCM_CHANNELS]);
        push(&mut buffer, 7, START_FRAMES);
        buffer.render(&mut out);
        assert_eq!(out, [0; 96 * PCM_CHANNELS]);
        push(&mut buffer, 7, RECOVERY_FRAMES - START_FRAMES);
        buffer.render(&mut out);
        check(&out, 7);
    }

    #[test]
    fn sixty_ms_preroll_absorbs_coalesced_packets_without_draining() {
        let mut buffer = JitterBuffer::new();
        let mut output = [0; 96 * PCM_CHANNELS];
        // 512-frame packets at 48 kHz, released in groups of three,
        // creating recurring ~32 ms gaps without losing data.
        let mut sent = 0;
        for tick in 0..500 {
            let available = tick * 96 / (512 * 3) * 3;
            while sent < available {
                push(&mut buffer, 1, 512);
                sent += 1;
            }
            buffer.render(&mut output);
            if tick >= 33 {
                check(&output, 1);
            }
        }
        assert_eq!((buffer.underruns, buffer.dropped_frames), (0, 0));
    }

    #[test]
    fn overflow_drops_only_oldest_samples_and_does_not_grow() {
        let mut buffer = JitterBuffer::new();
        push(&mut buffer, 1, 96);
        push(&mut buffer, 2, CAPACITY_FRAMES);
        assert_eq!(buffer.frames.len(), CAPACITY_FRAMES);
        assert_eq!(buffer.dropped_frames, 96);
        let mut out = [0; 96 * PCM_CHANNELS];
        buffer.render(&mut out);
        check(&out, 2);
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-server/unit/http/websocket/hardware_playback.rs"]
mod playback_tests;
