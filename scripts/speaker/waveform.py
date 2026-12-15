"""Create a 48 kHz stereo test WAV."""
import argparse
import struct
import wave
from pathlib import Path

SYNC = 0xB715DA690CDF428E


def generate(path):
    state = 717

    def sample():
        nonlocal state
        state = (1664525 * state + 1013904223) & 0xffffffff
        magnitude = 32 + ((state >> 16) % 225)
        return magnitude if state >> 31 else -magnitude

    signal = bytearray()
    for i in range(64):
        value = 512 if SYNC & (1 << (63 - i)) else -512
        signal += struct.pack('<hh', value, -value)
    for _ in range(480000):
        signal += struct.pack('<hh', sample(), sample())
    with wave.open(str(path), 'wb') as wav:
        wav.setparams((2, 2, 48000, 0, 'NONE', ''))
        wav.writeframes(bytes(48000) + signal + bytes(48000))


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('wav', type=Path)
    generate(parser.parse_args().wav)
