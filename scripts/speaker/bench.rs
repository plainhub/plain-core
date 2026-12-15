const PCM_CHANNELS: usize = 2;
const PCM_FRAME_BYTES: usize = 4;
#[path = "../../plain-server/src/http/websocket/hardware_jitter.rs"]
mod jitter;
fn main() {
    let mut buffer = jitter::PlaybackBuffer::new();
    let mut samples = [0i16; 192];
    let packet = [1u8, 0, 2, 0].repeat(512);
    for _ in 0..6 {
        buffer.enqueue(&packet);
    }
    let mut sent = 0;
    let mut times = Vec::with_capacity(30000);
    for i in 0..30000 {
        if sent <= i * 96 {
            buffer.enqueue(&packet);
            sent += 512;
        }
        let start = std::time::Instant::now();
        buffer.render(std::hint::black_box(&mut samples));
        times.push(start.elapsed().as_nanos());
        assert_eq!(samples[0], 1);
    }
    times.sort_unstable();
    println!(
        "30k callbacks, median={}ns p99={}ns max={}ns stats={:?}",
        times[15000],
        times[29700],
        times[29999],
        buffer.stats()
    );
}
