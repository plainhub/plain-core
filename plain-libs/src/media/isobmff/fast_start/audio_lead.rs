use super::super::{atoms, child, samples};
use std::ops::Range;

// Rotate [earlier chunks, first audio chunk] to [audio, earlier chunks].
// All positions here are in the virtual file after moov relocation.
pub(super) struct Lead {
    start: u64,
    audio: Range<u64>,
}

impl Lead {
    pub(super) fn plan(movie: &[u8], media: &Range<u64>, delta: u64) -> Option<Self> {
        let start = media.start.checked_add(delta)?;
        let end = media.end.checked_add(delta)?;
        let mut audio = None;
        let mut video = false;
        let mut tracks = Vec::new();
        for track in atoms(movie)?.into_iter().filter(|a| &a.kind == b"trak") {
            let mdia = child(track.data, b"mdia")?;
            let table = child(child(mdia, b"minf")?, b"stbl")?;
            match child(mdia, b"hdlr")?.get(8..12)? {
                b"soun" if audio.is_none() => {
                    samples::visit_chunks(table, |chunk| {
                        if audio.is_none() {
                            audio = Some(chunk);
                        }
                        Some(())
                    })?;
                }
                b"vide" => video = true,
                b"meta" => {}
                _ => return None,
            }
            tracks.push(table);
        }
        let audio = audio?;
        if !video
            || audio.start.checked_sub(start)? < 256 * 1024
            || audio.end > end
            || !(1..=128 * 1024).contains(&(audio.end - audio.start))
        {
            return None;
        }
        // Never split an existing sample or move a shared chunk.
        let mut found = false;
        for table in tracks {
            samples::visit_chunks(table, |chunk| {
                if chunk.start < start || chunk.end > end {
                    return None;
                }
                if chunk.start < audio.end && chunk.end > audio.start {
                    if found || chunk != audio {
                        return None;
                    }
                    found = true;
                }
                Some(())
            })?;
        }
        Some(Self { start, audio })
    }

    pub(super) fn output(&self, offset: u64) -> u64 {
        let size = self.audio.end - self.audio.start;
        if self.audio.contains(&offset) {
            self.start + (offset - self.audio.start)
        } else if (self.start..self.audio.start).contains(&offset) {
            offset + size
        } else {
            offset
        }
    }

    pub(super) fn source(&self, pos: u64, offset: u64, limit: u64) -> (u64, u64) {
        let size = self.audio.end - self.audio.start;
        if pos < self.start {
            (offset, limit.min(self.start))
        } else if pos < self.start + size {
            (offset + (self.audio.start - self.start), self.start + size)
        } else if pos < self.audio.end {
            (offset - size, self.audio.end)
        } else {
            (offset, limit)
        }
    }
}
