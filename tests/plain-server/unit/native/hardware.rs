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
