// Test-only observer. No microphone, audio recording or file I/O in the callback.
use std::{
    cell::RefCell,
    sync::{
        OnceLock,
        mpsc::{SyncSender, sync_channel},
    },
};

const FRAMES: usize = 480_000;
const SYNC: u64 = 0xB715DA690CDF428E;
static RESULTS: OnceLock<SyncSender<Measurement>> = OnceLock::new();

#[derive(Default)]
struct Measurement {
    sync: u64,
    state: u32,
    frames: usize,
    mismatches: usize,
    silent: usize,
    xx: i64,
    xy: i64,
    yy: i64,
    error: i64,
}

impl Measurement {
    fn feed(&mut self, stereo: &[i16]) -> bool {
        if self.sync != SYNC {
            self.sync = (self.sync << 1) | u64::from(stereo[0] > stereo[1]);
            if self.sync == SYNC {
                self.state = 717;
            }
            return false;
        }
        let mut wrong = false;
        for &sample in stereo {
            self.state = self.state.wrapping_mul(1664525).wrapping_add(1013904223);
            let magnitude = 32 + ((self.state >> 16) % 225) as i64;
            let x = if self.state >> 31 == 1 {
                magnitude
            } else {
                -magnitude
            };
            let y = sample as i64;
            self.xx += x * x;
            self.xy += x * y;
            self.yy += y * y;
            self.error += (x - y) * (x - y);
            wrong |= x != y;
        }
        self.mismatches += usize::from(wrong);
        self.silent += usize::from(stereo == [0, 0]);
        self.frames += 1;
        self.frames == FRAMES
    }
}

pub(super) fn observe(output: &[i16]) {
    thread_local! {static STATE: RefCell<Measurement> = RefCell::default();}
    STATE.with_borrow_mut(|state| {
        for frame in output.chunks_exact(2) {
            if state.feed(frame) {
                let _ = RESULTS.get().unwrap().try_send(std::mem::take(state));
            }
        }
    });
}

pub(super) fn init() {
    #[link(name = "log")]
    unsafe extern "C" {
        fn __android_log_write(priority: i32, tag: *const i8, text: *const i8) -> i32;
    }
    RESULTS.get_or_init(|| {
        let (tx, rx) = sync_channel::<Measurement>(2);
        std::thread::spawn(move || {
            for m in rx {
                let correlation = m.xy as f64 / ((m.xx as f64)*(m.yy as f64)).sqrt();
                let snr = 10. * (m.xx as f64 / m.error as f64).log10();
                let line = std::ffi::CString::new(format!(
                    "frames={} mismatches={} silent={} correlation={correlation:.10} snr_db={snr:.2} squared_error={}",
                    m.frames, m.mismatches, m.silent, m.error
                )).unwrap();
                unsafe { __android_log_write(4,c"PlainWave".as_ptr().cast(),line.as_ptr().cast()); }
            }
        });
        tx
    });
}
