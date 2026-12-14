
use super::*;

#[test]
fn stereo_packets_require_whole_frames_and_respect_the_limit() {
    assert!(valid_pcm_packet(&[])); // keepalive
    assert!(valid_pcm_packet(&[0; 4]));
    assert!(valid_pcm_packet(&[0; MAX_AUDIO_BYTES]));
    assert!(!valid_pcm_packet(&[0; 2]));
    assert!(!valid_pcm_packet(&[0; MAX_AUDIO_BYTES + 4]));
}

#[test]
fn hardware_inputs_validate_kind_size_and_framing() {
    use HardwareType::*;
    assert!(valid_capture(Microphone, &[0; 1920]));
    assert!(!valid_capture(Microphone, &[]));
    assert!(!valid_capture(Microphone, &[0; 3]));
    assert!(!valid_capture(Microphone, &[0; MAX_AUDIO_BYTES + 2]));
    assert!(!valid_capture(Speaker, &[0; 4]));
    assert!(!valid_capture(Camera, &[0; 1920]));
    assert!(!valid_capture(Camera, &[255, 216, 0]));
    assert!(!valid_capture(Camera, &[255, 216, 0, 255, 217]));
    let mut packet = vec![0x56, 0x19, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 1, 0x67];
    assert!(valid_capture(Camera, &packet));
    for n in 0..packet.len() {
        assert!(!valid_capture(Camera, &packet[..n]));
    }
    packet[1] = 4;
    assert!(!valid_capture(Camera, &packet));
    packet[1] = 0;
    packet.resize(frame_limit(Camera) + 1, 0);
    assert!(!valid_capture(Camera, &packet));
}
