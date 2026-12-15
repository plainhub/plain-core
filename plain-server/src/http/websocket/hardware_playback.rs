// Android 9+ already provides AAudio. A stream belongs exclusively to the
// receiving task. AAudio pulls frames from a bounded shared buffer.
use super::{
    PCM_CHANNELS,
    jitter::{PlaybackBuffer, SAMPLE_RATE},
};
use plain_libs::anyhow::{Result, anyhow, ensure};
use std::{
    ffi::{c_int, c_void},
    ptr::{self, NonNull},
    slice,
};

#[cfg(all(debug_assertions, feature = "speaker-waveform-test"))]
#[path = "../../../../scripts/speaker/waveform.rs"]
mod waveform;

type Builder = c_void;
type Stream = c_void;
type DataCallback = unsafe extern "C" fn(*mut Stream, *mut c_void, *mut c_void, c_int) -> c_int;

#[link(name = "aaudio")]
unsafe extern "C" {
    fn AAudio_createStreamBuilder(builder: *mut *mut Builder) -> c_int;
    fn AAudioStreamBuilder_delete(builder: *mut Builder) -> c_int;
    fn AAudioStreamBuilder_setSampleRate(builder: *mut Builder, rate: c_int);
    fn AAudioStreamBuilder_setChannelCount(builder: *mut Builder, count: c_int);
    fn AAudioStreamBuilder_setFormat(builder: *mut Builder, format: c_int);
    fn AAudioStreamBuilder_setPerformanceMode(builder: *mut Builder, mode: c_int);
    fn AAudioStreamBuilder_setDataCallback(
        builder: *mut Builder,
        callback: DataCallback,
        context: *mut c_void,
    );
    fn AAudioStreamBuilder_openStream(builder: *mut Builder, stream: *mut *mut Stream) -> c_int;
    fn AAudioStream_getSampleRate(stream: *mut Stream) -> c_int;
    fn AAudioStream_getChannelCount(stream: *mut Stream) -> c_int;
    fn AAudioStream_getFormat(stream: *mut Stream) -> c_int;
    fn AAudioStream_getFramesPerBurst(stream: *mut Stream) -> c_int;
    fn AAudioStream_setBufferSizeInFrames(stream: *mut Stream, frames: c_int) -> c_int;
    fn AAudioStream_requestStart(stream: *mut Stream) -> c_int;
    fn AAudioStream_requestPause(stream: *mut Stream) -> c_int;
    fn AAudioStream_requestFlush(stream: *mut Stream) -> c_int;
    fn AAudioStream_close(stream: *mut Stream) -> c_int;
}

const PCM_I16: c_int = 1;
const LOW_LATENCY: c_int = 12;
const CALLBACK_CONTINUE: c_int = 0;

pub(super) struct Output {
    stream: NonNull<Stream>,
    buffer: Box<PlaybackBuffer>,
}

// AAudio streams can move between threads; only the owning task calls them.
unsafe impl Send for Output {}

fn check(code: c_int) -> Result<c_int> {
    ensure!(code >= 0, "Android speaker error ({code})");
    Ok(code)
}

unsafe extern "C" fn render(
    _: *mut Stream,
    context: *mut c_void,
    audio: *mut c_void,
    frames: c_int,
) -> c_int {
    if frames > 0 {
        // The stream is configured as stereo PCM16, and the owner keeps context alive until close.
        let output = unsafe {
            slice::from_raw_parts_mut(audio.cast::<i16>(), frames as usize * PCM_CHANNELS)
        };
        let buffer = unsafe { &*context.cast::<PlaybackBuffer>() };
        buffer.render(output);
        #[cfg(all(debug_assertions, feature = "speaker-waveform-test"))]
        waveform::observe(output);
    }
    CALLBACK_CONTINUE
}

impl Output {
    pub(super) fn open() -> Result<Self> {
        #[cfg(all(debug_assertions, feature = "speaker-waveform-test"))]
        waveform::init();
        let mut builder = ptr::null_mut();
        let mut stream = ptr::null_mut();
        let mut buffer = Box::new(PlaybackBuffer::new());
        unsafe {
            check(AAudio_createStreamBuilder(&mut builder))?;
            ensure!(!builder.is_null(), "Android speaker unavailable");
            AAudioStreamBuilder_setSampleRate(builder, SAMPLE_RATE);
            AAudioStreamBuilder_setChannelCount(builder, PCM_CHANNELS as c_int);
            AAudioStreamBuilder_setFormat(builder, PCM_I16);
            AAudioStreamBuilder_setPerformanceMode(builder, LOW_LATENCY);
            AAudioStreamBuilder_setDataCallback(
                builder,
                render,
                (&mut *buffer as *mut PlaybackBuffer).cast(),
            );
            let result = AAudioStreamBuilder_openStream(builder, &mut stream);
            AAudioStreamBuilder_delete(builder);
            check(result)?;
            let output = Self {
                stream: NonNull::new(stream)
                    .ok_or_else(|| anyhow!("Android speaker unavailable"))?,
                buffer,
            };
            ensure!(
                AAudioStream_getSampleRate(stream) == SAMPLE_RATE
                    && AAudioStream_getChannelCount(stream) == PCM_CHANNELS as c_int
                    && AAudioStream_getFormat(stream) == PCM_I16,
                "Android speaker format mismatch"
            );
            let burst = AAudioStream_getFramesPerBurst(stream);
            if burst > 0 {
                AAudioStream_setBufferSizeInFrames(stream, burst.saturating_mul(4).max(960));
            }
            check(AAudioStream_requestStart(stream))?;
            Ok(output)
        }
    }

    pub(super) fn enqueue(&mut self, bytes: &[u8]) {
        self.buffer.enqueue(bytes);
    }
}

impl Drop for Output {
    fn drop(&mut self) {
        unsafe {
            AAudioStream_requestPause(self.stream.as_ptr());
            AAudioStream_requestFlush(self.stream.as_ptr());
            AAudioStream_close(self.stream.as_ptr());
        }
        let (underruns, dropped_frames) = self.buffer.stats();
        log::debug!("Speaker buffer: underruns={underruns}, dropped_frames={dropped_frames}");
    }
}
