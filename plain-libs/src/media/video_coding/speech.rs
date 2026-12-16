use super::super::bits::Bits;
use super::{
    aac::{Aac, SAMPLES},
    amr_nb, amr_wb, invalid,
};
use std::io;

// Shared RFC 4867 storage parsing adapted from amr-nb and amr-wb (see SOURCE.json).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RxFrameType {
    SpeechGood,
    SpeechLost,
    SpeechBad,
    SidFirst,
    SidUpdate,
    SidBad,
    NoData,
}

fn read_frame<const N: usize>(
    packet: &mut &[u8],
    order: &[&[i16]],
) -> io::Result<(RxFrameType, usize, [i16; N])> {
    use RxFrameType::*;
    let (&header, data) = packet.split_first().ok_or_else(invalid)?;
    let ft = (header >> 3) & 15;
    let good = header & 4 != 0;
    let wide = order.len() == 9;
    let mut bits = [0; N];
    let mut reader = Bits::new(data);
    let mut read = |n| {
        reader.read(n).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "data ends inside a header or frame",
            )
        })
    };
    let (kind, mode, bytes) = if let Some(indices) = order.get(ft as usize) {
        for &i in *indices {
            bits[i as usize] = read(1)? as i16;
        }
        (
            if good { SpeechGood } else { SpeechBad },
            ft as usize,
            indices.len().div_ceil(8),
        )
    } else if ft as usize == order.len() {
        for bit in &mut bits[..35] {
            *bit = read(1)? as i16;
        }
        let update = read(1)? != 0;
        let mode = if wide {
            read(4)?
        } else {
            read(3)?.reverse_bits() >> 29
        };
        let kind = if !good {
            SidBad
        } else if update {
            SidUpdate
        } else {
            SidFirst
        };
        (kind, mode as usize, 5)
    } else if ft == 15 {
        (NoData, 0, 0)
    } else if wide && ft == 14 {
        (SpeechLost, 0, 0)
    } else {
        if !wide && (9..=11).contains(&ft) && data.len() < if ft == 9 { 6 } else { 5 } {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "data ends inside a header or frame",
            ));
        }
        let codec = if wide { "AMR-WB" } else { "AMR" };
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported {codec} frame type {ft}"),
        ));
    };
    *packet = &data[bytes..];
    Ok((kind, mode, bits))
}

enum Decoder {
    Narrow(Box<amr_nb::Decoder>),
    Wide(Box<amr_wb::Decoder>),
}

pub(crate) struct Speech {
    decoder: Decoder,
    encoder: Aac,
    pending: Vec<i16>,
}

impl Speech {
    pub fn new(wide: bool) -> Self {
        let decoder = if wide {
            Decoder::Wide(Box::new(amr_wb::Decoder::new()))
        } else {
            Decoder::Narrow(Box::new(amr_nb::Decoder::new()))
        };
        Self {
            decoder,
            encoder: Aac::new(wide),
            pending: Vec::with_capacity(SAMPLES + 320),
        }
    }
    pub fn convert(
        &mut self,
        mut packet: &[u8],
        mut write: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<usize> {
        let mut count = 0;
        let mut push = |pcm: &[i16]| -> io::Result<()> {
            count += pcm.len();
            self.pending.extend_from_slice(pcm);
            if self.pending.len() >= SAMPLES {
                write(
                    &self
                        .encoder
                        .encode(self.pending[..SAMPLES].try_into().unwrap()),
                )?;
                self.pending.drain(..SAMPLES);
            }
            Ok(())
        };
        while !packet.is_empty() {
            match &mut self.decoder {
                Decoder::Narrow(decoder) => {
                    let (kind, mode, bits) = read_frame(&mut packet, &amr_nb::ORDER)?;
                    let mut pcm = [0; 160];
                    decoder.decode(kind, amr_nb::Mode::ALL[mode], &bits, &mut pcm);
                    push(&pcm)?;
                }
                Decoder::Wide(decoder) => {
                    let (kind, mode, bits) = read_frame(&mut packet, &amr_wb::ORDER)?;
                    let mut pcm = [0; 320];
                    decoder.decode(
                        kind,
                        amr_wb::Mode::ALL
                            .get(mode)
                            .copied()
                            .unwrap_or(amr_wb::Mode::MD66),
                        &bits,
                        &mut pcm,
                    );
                    push(&pcm)?;
                }
            }
        }
        if count == 0 {
            return Err(invalid());
        }
        Ok(count)
    }
    pub fn finish(mut self, mut write: impl FnMut(&[u8]) -> io::Result<()>) -> io::Result<()> {
        if !self.pending.is_empty() {
            self.pending.resize(SAMPLES, 0);
            write(
                &self
                    .encoder
                    .encode(self.pending.as_slice().try_into().unwrap()),
            )?;
        }
        write(&self.encoder.encode(&[0; SAMPLES]))
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/video_coding/speech.rs"]
mod tests;
