use super::{atoms, child, header, payload, rewrite, u32_at};
use std::{
    io::{self, Read, Seek, SeekFrom, Write},
    ops::Range,
    sync::atomic::AtomicBool,
};

fn metadata(data: &[u8]) -> Option<()> {
    let data = data.strip_prefix(&[0; 4]).unwrap_or(data);
    atoms(data)?
        .iter()
        .all(|a| matches!(&a.kind, b"hdlr" | b"keys" | b"ilst"))
        .then_some(())
}

pub(super) fn local_tracks(movie: &[u8]) -> Option<()> {
    for item in atoms(movie)? {
        match &item.kind {
            b"mvhd" | b"free" => {}
            b"meta" => metadata(item.data)?,
            b"udta" => {
                for entry in atoms(item.data)? {
                    if &entry.kind == b"meta" {
                        metadata(entry.data)?;
                    } else if entry.kind[0] != 0xa9 {
                        return None;
                    }
                }
            }
            b"trak" => {
                let mdia = child(item.data, b"mdia")?;
                let minf = child(mdia, b"minf")?;
                let dref = child(child(minf, b"dinf")?, b"dref")?;
                let refs = atoms(dref.get(8..)?)?;
                if u32_at(dref, 4)? != 1
                    || refs.len() != 1
                    || !matches!(&refs[0].kind, b"url " | b"alis")
                    || refs[0].data != [0, 0, 0, 1]
                {
                    return None;
                }
                let table = child(minf, b"stbl")?;
                let stsd = child(table, b"stsd")?;
                // Android's MPEG4Writer stores two MIME strings without a
                // SampleEntry header. Only accept its known local metadata
                // layout, after validating the sole self-contained data ref.
                let android_metadata = child(mdia, b"hdlr").and_then(|data| data.get(8..12)) == Some(b"meta")
                    && stsd.get(..8) == Some(&[0, 0, 0, 0, 0, 0, 0, 1])
                    && matches!(atoms(&stsd[8..])?.as_slice(), [entry]
                        if &entry.kind == b"mett" && entry.data == b"application/meta\0application/meta\0");
                if !android_metadata {
                    let entries = rewrite::sample_descriptions(stsd)?;
                    if entries.is_empty() || entries.iter().any(|e| e.data.get(6..8) != Some(&[0, 1])) {
                        return None;
                    }
                }
                let mut offsets = 0;
                for entry in atoms(table)? {
                    match &entry.kind {
                        b"stco" | b"co64" => offsets += 1,
                        b"stsd" | b"stts" | b"ctts" | b"cslg" | b"stss" | b"stsc" | b"stsz"
                        | b"stz2" | b"sdtp" | b"sgpd" | b"sbgp" | b"stps" => {}
                        _ => return None,
                    }
                }
                if offsets != 1 {
                    return None;
                }
                if atoms(item.data)?
                    .iter()
                    .any(|a| !matches!(&a.kind, b"tkhd" | b"tapt" | b"edts" | b"mdia" | b"tref"))
                    || atoms(mdia)?
                        .iter()
                        .any(|a| !matches!(&a.kind, b"mdhd" | b"hdlr" | b"minf" | b"elng"))
                    || atoms(minf)?.iter().any(|a| {
                        !matches!(
                            &a.kind,
                            b"vmhd" | b"smhd" | b"nmhd" | b"hdlr" | b"dinf" | b"stbl"
                        )
                    })
                {
                    return None;
                }
            }
            _ => return None,
        }
    }
    Some(())
}

// A single flat movie can be served as a prefix, an in-memory index and a
// contiguous source extent. Fragment references need the full remuxer.
struct Layout {
    insert: u64,
    media: Range<u64>,
    movie: Range<u64>,
    header: usize,
}

fn layout(reader: &mut (impl Read + Seek), length: u64) -> Option<Layout> {
    let mut offset = 0;
    let mut media = None;
    let mut movie = None;
    while offset < length {
        let (kind, start, end) = header(reader, offset, length)?;
        match &kind {
            b"ftyp" | b"wide" | b"free" | b"skip" => {}
            b"mdat" if media.is_none() => media = Some((offset, start..end)),
            b"moov" if movie.is_none() => movie = Some((offset..end, (start - offset) as usize)),
            _ => return None,
        }
        offset = end;
    }
    let (movie, header) = movie?;
    let (insert, media) = media?;
    Some(Layout {
        insert,
        media,
        movie,
        header,
    })
}

fn relocate(movie: &mut [u8], layout: &Layout) -> Option<()> {
    if u32_at(movie, 0)? == 0 {
        return None;
    }
    local_tracks(&movie[layout.header..])?;
    let delta = movie.len() as u64;
    rewrite::shift_chunks(
        &mut movie[layout.header..],
        delta,
        layout.media.start..=layout.media.end.checked_sub(1)?,
    )
}

fn plan(reader: &mut (impl Read + Seek), length: u64) -> Option<(Range<u64>, Vec<u8>)> {
    let layout = layout(reader, length)?;
    if layout.movie.end != length {
        return None;
    }
    let mut movie = payload(reader, layout.movie.start, length)?;
    relocate(&mut movie, &layout)?;
    Some((layout.insert..layout.movie.start, movie))
}

mod audio_lead;

pub struct VideoPreview {
    lead: Option<audio_lead::Lead>,
    file: std::fs::File,
    length: u64,
    position: u64,
    insert: u64,
    movie: Vec<u8>,
    resume: u64,
}

impl VideoPreview {
    #[cfg(test)]
    pub(super) fn open(path: &std::path::Path) -> Option<Self> {
        Self::from_file(std::fs::File::open(path).ok()?)
    }

    // Use the same descriptor that was inspected for the container brand.
    // Layout parsing seeks from the beginning regardless of its current position.
    pub fn from_file(mut file: std::fs::File) -> Option<Self> {
        let length = file.metadata().ok()?.len();
        let layout = layout(&mut file, length)?;
        let mut movie = payload(&mut file, layout.movie.start, layout.movie.end)?;
        let body = &mut movie[layout.header..];
        if child(body, b"mvex").is_some() {
            return None;
        }
        let mut lead = None;
        let mut insert = layout.movie.start;
        let mut resume = layout.movie.end;
        // Retire metadata in place to keep every existing offset valid.
        let dropped = super::metadata_tracks::metadata_tracks(body).ok()?;
        if dropped.is_empty() {
            if layout.movie.end == length {
                relocate(&mut movie, &layout)?;
                let delta = movie.len() as u64;
                lead = audio_lead::Lead::plan(&movie[layout.header..], &layout.media, delta);
                if let Some(lead) = &lead {
                    rewrite::map_chunks(&mut movie[layout.header..], |offset| Some(lead.output(offset)))?;
                }
                insert = layout.insert;
                resume = insert;
            } else {
                // No overlay is necessary for an already streamable movie.
                movie = Vec::new();
                insert = 0;
                resume = 0;
            }
        }
        Some(Self {
            lead,
            file,
            length,
            position: 0,
            insert,
            movie,
            resume,
        })
    }

    pub fn length(&self) -> u64 {
        self.length
    }
}

impl Seek for VideoPreview {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        self.position = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => self.position.checked_add_signed(n),
            SeekFrom::End(n) => self.length.checked_add_signed(n),
        }
        .ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.position)
    }
}

impl Read for VideoPreview {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let mut written = 0;
        let end = self.insert + self.movie.len() as u64;
        // Fill across boundaries so the first HTTP chunk includes the index
        // and the beginning of the media, even with a very short ftyp.
        while written < buffer.len() && self.position < self.length {
            let pos = self.position;
            let dst = &mut buffer[written..];
            let count = if pos >= self.insert && pos < end {
                (&self.movie[(pos - self.insert) as usize..]).read(dst)?
            } else {
                let (offset, limit) = if pos < self.insert {
                    (pos, self.insert)
                } else {
                    (self.resume + (pos - end), self.length)
                };
                let (offset, limit) = match &self.lead {
                    Some(lead) => lead.source(pos, offset, limit),
                    None => (offset, limit),
                };
                let len = (limit - pos).min(dst.len() as u64) as usize;
                #[cfg(unix)]
                {
                    use std::os::unix::fs::FileExt;
                    self.file.read_at(&mut dst[..len], offset)?
                }
                #[cfg(not(unix))]
                {
                    self.file.seek(SeekFrom::Start(offset))?;
                    self.file.read(&mut dst[..len])?
                }
            };
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            self.position += count as u64;
            written += count;
        }
        Ok(written)
    }
}

pub(super) fn apply(
    reader: &mut (impl Read + Seek),
    writer: &mut impl Write,
    canceled: &AtomicBool,
) -> io::Result<bool> {
    let length = reader.seek(SeekFrom::End(0))?;
    let Some((media, movie)) = plan(reader, length) else {
        return Ok(false);
    };
    reader.seek(SeekFrom::Start(0))?;
    rewrite::copy(reader, writer, media.start, canceled)?;
    rewrite::check_canceled(canceled)?;
    writer.write_all(&movie)?;
    rewrite::copy(reader, writer, media.end - media.start, canceled)?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/media/isobmff/fast_start.rs"]
mod tests;
