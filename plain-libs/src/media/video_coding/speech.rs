use super::{
    aac::{Aac, SAMPLES},
    amr_nb, amr_wb, bad, invalid,
};
use std::io;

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
        packet: &[u8],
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
        match &mut self.decoder {
            Decoder::Narrow(decoder) => {
                for frame in amr_nb::rfc4867::read_storage(packet) {
                    let f = frame.map_err(bad)?;
                    let mut pcm = [0; 160];
                    decoder.decode(f.frame_type, f.mode, &f.bits, &mut pcm);
                    push(&pcm)?;
                }
            }
            Decoder::Wide(decoder) => {
                for frame in amr_wb::rfc4867::read_storage(packet) {
                    let f = frame.map_err(bad)?;
                    let mut pcm = [0; 320];
                    decoder.decode(f.frame_type, f.mode, &f.bits, &mut pcm);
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
