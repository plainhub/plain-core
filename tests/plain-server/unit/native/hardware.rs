use super::{CaptureFrame, CaptureOutput, VideoOutput};

#[tokio::test]
async fn native_video_preserves_rotation_and_annex_b_boundaries() {
    let mut output = VideoOutput(Vec::new());
    let frame = |hevc| CaptureFrame::Video {
        data: &[0, 0, 1, 0x65],
        key: true,
        turns: 3,
        hevc,
    };
    output.write(frame(false)).await.unwrap();
    assert_eq!(output.0, [0, 0, 0, 4, 3, 0, 0, 1, 0x65]);
    assert!(output.write(frame(true)).await.is_err());
    assert!(output.write(CaptureFrame::Pcm(vec![1])).await.is_err());
    assert_eq!(output.0.len(), 9);
}

#[test]
fn camera_catches_up_at_latest_key_without_breaking_dependencies() {
    use super::{CaptureQueue, HardwareType::Camera};
    let mut q = CaptureQueue::default();
    for i in 0..95 {
        assert!(q.can_read(Camera));
        q.push(Camera, vec![0x56, u8::from(i % 60 == 0), i]);
    }
    for i in 60..95 {
        assert_eq!(q.pop()[2], i);
    }
    assert_eq!(q.bytes, 0);
    assert!(q.frames.is_empty());
}

#[test]
fn camera_read_ahead_is_bounded_and_audio_is_immediate() {
    use super::{
        CaptureQueue,
        HardwareType::{Camera, Microphone},
    };
    let mut q = CaptureQueue::default();
    q.push(Microphone, vec![0, 1]);
    assert!(!q.can_read(Microphone));
    assert_eq!(q.pop(), [0, 1]);
    for _ in 0..120 {
        q.push(Camera, vec![0x56, 0]);
    }
    assert!(!q.can_read(Camera));
    q.pop();
    assert!(q.can_read(Camera));
    q.push(Camera, vec![0x56, 1]);
    for _ in 0..3 {
        q.push(Camera, vec![0; 1024 * 1024]);
    }
    assert!(!q.can_read(Camera));
}

#[test]
fn continuous_camera_keys_cannot_starve_output() {
    use super::{CaptureQueue, HardwareType::Camera};
    let mut q = CaptureQueue::default();
    for i in 0..120 {
        q.push(Camera, vec![0x56, 1, i]);
    }
    assert!(!q.can_read(Camera));
    assert_eq!(q.pop()[2], 119);
    assert!(q.can_read(Camera));
}
