# Speaker checks

Run from the plain-core root. Use a paired development phone and an otherwise quiet Mac.

* Compile `scripts/speaker/bench.rs` with rustc edition 2024 for the device ABI. Match the app's optimization level and compare repeated runs in alternating order on the same device. Each run measures 30,000 callbacks of 96 stereo frames. This measures buffer work only.
* For the digital waveform check, enable the Cargo feature `plain-server/speaker-waveform-test` in a debug Android build. Generate the signal with `python3 scripts/speaker/waveform.py /tmp/speaker.wav`. Connect Speaker, route the Mac to PlainApp Speaker at unity gain, and run `afplay /tmp/speaker.wav`. Read the Android log tag `PlainWave`. Expect one report with 480,000 frames, zero mismatches and zero silent frames on a bit-exact path. A missing report means no valid measurement. The check compares the AAudio input after jitter buffering, before Android mixing and the physical speaker. Disable the feature after testing.
* For stability, use a regular build. Identify the outgoing PCM connection in macOS nettop by its continuous traffic and pass its unique endpoint suffix. The sampler expects one active Android AAudio stream and the macOS nettop CSV layout.

```sh
python3 scripts/speaker/soak.py --serial "$SERIAL" --mac-pid "$PID" --endpoint "$ENDPOINT" --csv soak.csv
python3 scripts/speaker/check_soak.py soak.csv
```

The default duration is 1,800 seconds. Missing intervals, a changed stream, stalls, device underruns and playback rate errors fail the check. AAudio counters alone cannot detect silence inserted by the app.
