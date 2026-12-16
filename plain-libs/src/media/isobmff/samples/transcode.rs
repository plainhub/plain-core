use super::super::{atoms, child, header, payload, rewrite, u32_at};
use super::{
    VideoTrack,
    flat_tables::{atom, push_timing, replace, table, timing, words},
    invalid, mobile, required,
    tables::Classic,
};
use crate::media::video_coding::Converter;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::AtomicBool,
};

pub const MAX_3GP_INPUT_BYTES: u64 = 512 * 1024 * 1024;
const MAX_OUTPUT_BYTES: u64 = 1024 * 1024 * 1024;
pub(super) const MAX_SECONDS: u64 = 600;

pub(super) struct Media {
    file: File,
    pub(super) size: u64,
}

impl Write for Media {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > MAX_OUTPUT_BYTES - self.size {
            return Err(io::ErrorKind::FileTooLarge.into());
        }
        let n = self.file.write(bytes)?;
        self.size += n as u64;
        Ok(n)
    }
    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

fn duration_limit(header: &[u8]) -> io::Result<u64> {
    let (scale, duration) = required(super::super::time_header(header))?;
    let limit = MAX_SECONDS * u64::from(scale);
    if duration > limit {
        return Err(invalid());
    }
    Ok(limit)
}

fn movie(input: &mut File) -> io::Result<Vec<u8>> {
    let length = input.metadata()?.len();
    let mut offset = 0;
    while offset < length {
        let (kind, start, end) = required(header(input, offset, length))?;
        if &kind == b"moov" {
            return required(payload(input, start, end));
        }
        offset = end;
    }
    Err(invalid())
}

pub(super) fn chunk(table_bytes: &mut Vec<u8>, offset: u64, count: u32) {
    let mut chunk = Vec::new();
    words(&mut chunk, &[1, count, 1]);
    table(table_bytes, b"stsc", 0, 1, chunk);
    table(table_bytes, b"co64", 0, 1, offset.to_be_bytes().to_vec());
}

fn video_timing(track: &VideoTrack, source: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let mut pts = Vec::with_capacity(track.sample_count as usize);
    let mut end = 0i64;
    for &(count, delta) in &track.classic.timing {
        for _ in 0..count {
            pts.push(end);
            end = end.checked_add(i64::try_from(delta).ok()?)?;
        }
    }
    if let Some(ctts) = child(source, b"ctts") {
        let version = u32_at(ctts, 0)?;
        if !matches!(version, 0 | 0x01000000)
            || ctts.len() != 8 + 8 * usize::try_from(u32_at(ctts, 4)?).ok()?
        {
            return None;
        }
        let mut rest = pts.as_mut_slice();
        for row in ctts[8..].chunks_exact(8) {
            let (group, next) = rest.split_at_mut_checked(u32_at(row, 0)? as usize)?;
            let v = u32_at(row, 4)?;
            let offset = if version == 0 {
                i64::from(v)
            } else {
                i64::from(v as i32)
            };
            for t in group {
                *t = t.checked_add(offset)?;
            }
            rest = next;
        }
        if !rest.is_empty() {
            return None;
        }
        pts.sort_unstable();
    }
    let first = *pts.first()?;
    pts.push(end.checked_add(first)?);
    let mut rows = Vec::new();
    for pair in pts.windows(2) {
        let delta = u32::try_from(pair[1] - pair[0]).ok()?;
        if delta == 0 {
            return None;
        }
        push_timing(&mut rows, delta);
    }
    timing(out, b"stts", 0, &rows);
    if first < i64::from(i32::MIN) || first > i64::from(u32::MAX) {
        return None;
    }
    if first != 0 {
        timing(
            out,
            b"ctts",
            u32::from(first < 0),
            &[(track.sample_count, first as u32)],
        )
    }
    Some(())
}

fn video(
    input: &mut File,
    media: &mut Media,
    track: &VideoTrack,
    source: &[u8],
    entry: &super::super::Atom<'_>,
    cancel: &AtomicBool,
) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let delta = required(track.classic.timing.first())?.1 as u32;
    let mut codec = Converter::new(
        track.width,
        track.height,
        track.timescale,
        delta,
        track.nal_length_size == 0,
    )?;
    let mut avc = required(entry.data.get(..78))?.to_vec();
    avc[42..74].fill(0);
    atom(&mut avc, b"avcC", &codec.config()?);
    for item in required(atoms(&entry.data[78..]))? {
        if &item.kind == b"pasp" {
            atom(&mut avc, &item.kind, item.data)
        }
    }
    let mut stsd = vec![0, 0, 0, 0, 0, 0, 0, 1];
    atom(&mut stsd, b"avc1", &avc);
    atom(&mut out, b"stsd", &stsd);
    required(video_timing(track, source, &mut out))?;
    chunk(&mut out, media.size, track.sample_count);
    let mut sizes = Vec::new();
    words(&mut sizes, &[0, 0, track.sample_count]);
    let mut sync = Vec::new();
    let mut id = 0;
    let mut drain = |codec: &mut Converter| -> io::Result<()> {
        while let Some((packet, key)) = codec.receive()? {
            rewrite::check_canceled(cancel)?;
            id += 1;
            if id > track.sample_count {
                return Err(invalid());
            }
            if key {
                words(&mut sync, &[id])
            }
            words(
                &mut sizes,
                &[u32::try_from(packet.len()).map_err(|_| invalid())?],
            );
            media.write_all(&packet)?;
        }
        Ok(())
    };
    if &entry.kind == b"mp4v" {
        codec.submit(required(mobile::visual_config(entry.data))?)?;
    }
    for set in &track.parameter_sets {
        codec.submit(set)?
    }
    let mut sample = Vec::new();
    track.visit_samples(|range| {
        rewrite::check_canceled(cancel)?;
        let size = range.end - range.start;
        if size == 0 || size > 32 * 1024 * 1024 {
            return Err(invalid());
        }
        sample.resize(size as usize, 0);
        input.seek(SeekFrom::Start(range.start))?;
        input.read_exact(&mut sample)?;
        if track.nal_length_size == 0 {
            codec.submit(&sample)?;
            return drain(&mut codec);
        }
        let mut rest = sample.as_slice();
        while !rest.is_empty() {
            let (prefix, bytes) = required(rest.split_at_checked(track.nal_length_size))?;
            let len = prefix
                .iter()
                .fold(0usize, |a, &b| (a << 8) | usize::from(b));
            let (nal, next) = required(bytes.split_at_checked(len))?;
            rewrite::check_canceled(cancel)?;
            codec.submit(nal)?;
            drain(&mut codec)?;
            rest = next;
        }
        Ok(())
    })?;
    codec.finish()?;
    drain(&mut codec)?;
    if id != track.sample_count || sync.is_empty() {
        return Err(invalid());
    }
    atom(&mut out, b"stsz", &sizes);
    table(&mut out, b"stss", 0, sync.len() / 4, sync);
    Ok(out)
}

fn copy_track(
    input: &mut File,
    media: &mut Media,
    track: &VideoTrack,
    source: &[u8],
    cancel: &AtomicBool,
) -> io::Result<Vec<u8>> {
    let index = required(Classic::read(source))?;
    let mut out = Vec::new();
    for field in required(atoms(source))? {
        if matches!(
            &field.kind,
            b"stsd" | b"stts" | b"stsz" | b"sgpd" | b"sbgp" | b"ctts" | b"stss" | b"sdtp"
        ) {
            atom(&mut out, &field.kind, field.data)
        }
    }
    chunk(&mut out, media.size, index.sizes.count);
    let mut remaining = input.metadata()?.len();
    index.visit_ranges(1, |range| {
        remaining = required(remaining.checked_sub(range.end - range.start))?;
        if !track.within_media(range.start, range.end) {
            return Err(invalid());
        }
        input.seek(SeekFrom::Start(range.start))?;
        rewrite::copy(input, media, range.end - range.start, cancel)
    })?;
    Ok(out)
}

pub fn transcode_browser_video(
    input: &Path,
    output: &Path,
    cancel: &AtomicBool,
) -> io::Result<bool> {
    rewrite::check_canceled(cancel)?;
    let directory = output.parent().ok_or_else(invalid)?;
    let mut input = File::open(input)?;
    let track = VideoTrack::read_hevc(&mut input)?;
    let mut file = File::options().write(true).open(output)?;
    convert(input, track, &mut file, directory, cancel)
}

pub fn convert_3gp(
    mut input: File,
    output: &mut File,
    directory: &Path,
    cancel: &AtomicBool,
) -> io::Result<bool> {
    rewrite::check_canceled(cancel)?;
    if input.metadata()?.len() > MAX_3GP_INPUT_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    let track = VideoTrack::read(&mut input, mobile::describe)?;
    convert(input, track, output, directory, cancel)
}

fn convert(
    mut input: File,
    mut track: VideoTrack,
    file: &mut File,
    directory: &Path,
    cancel: &AtomicBool,
) -> io::Result<bool> {
    if file.metadata()?.len() != 0 {
        return Err(invalid());
    }
    if track.sample_count == 0
        || track.sample_count > 2_000_000
        || track.duration_ticks > MAX_SECONDS * u64::from(track.timescale)
    {
        return Err(invalid());
    }
    if !track.fragments.is_empty() {
        let mut flat = crate::temporary::tempfile_in(directory)?;
        if !super::flatten_fragments(&mut input, &mut flat, cancel)? {
            return Err(invalid());
        }
        input = flat;
        track = VideoTrack::read(&mut input, mobile::describe)?;
    }
    let source = movie(&mut input)?;
    let mut media = Media {
        file: crate::temporary::tempfile_in(directory)?,
        size: 0,
    };
    let mut moov = Vec::new();
    let mvhd = required(child(&source, b"mvhd"))?;
    duration_limit(mvhd)?;
    atom(&mut moov, b"mvhd", mvhd);
    let mut encoded = false;
    for item in required(atoms(&source))?
        .iter()
        .filter(|a| &a.kind == b"trak")
    {
        let mdia = required(child(item.data, b"mdia"))?;
        let kind = required(child(mdia, b"hdlr").and_then(|b| b.get(8..12)))?;
        if !(kind == b"soun" || kind == b"vide" && !encoded) {
            continue;
        }
        let minf = required(child(mdia, b"minf"))?;
        let dref = required(child(minf, b"dinf").and_then(|b| child(b, b"dref")))?;
        let refs = required(dref.get(8..).and_then(atoms))?;
        if u32_at(dref, 4) != Some(1)
            || refs.len() != 1
            || !matches!(&refs[0].kind, b"url " | b"alis")
            || refs[0].data != [0, 0, 0, 1]
        {
            return Err(invalid());
        }
        let stbl = required(child(minf, b"stbl"))?;
        let limit = duration_limit(required(child(mdia, b"mdhd"))?)?;
        let timing = required(child(stbl, b"stts").and_then(|b| super::tables::table(b, 8)))?;
        let mut remaining = limit;
        for row in timing.chunks_exact(8) {
            let n = u64::from(required(u32_at(row, 0))?);
            let delta = u64::from(required(u32_at(row, 4))?);
            if n == 0 || delta == 0 {
                return Err(invalid());
            }
            remaining = required(remaining.checked_sub(n * delta))?;
        }
        let stsd = required(child(stbl, b"stsd"))?;
        let entries = required(stsd.get(8..).and_then(atoms))?;
        if u32_at(stsd, 0) != Some(0)
            || u32_at(stsd, 4) != Some(entries.len() as u32)
            || entries.is_empty()
            || entries.iter().any(|e| e.data.get(6..8) != Some(&[0, 1]))
        {
            return Err(invalid());
        }
        let table_bytes = if kind == b"vide" {
            encoded = true;
            if &track.sample_entry == b"avc1" {
                copy_track(&mut input, &mut media, &track, stbl, cancel)?
            } else {
                video(
                    &mut input,
                    &mut media,
                    &track,
                    stbl,
                    required(entries.get(track.description as usize - 1))?,
                    cancel,
                )?
            }
        } else if entries.len() == 1 && matches!(&entries[0].kind, b"samr" | b"sawb") {
            let rebuilt = mobile::speech_track(
                &mut input,
                &mut media,
                &track,
                item.data,
                &entries[0].kind == b"sawb",
                cancel,
            )?;
            atom(&mut moov, b"trak", &rebuilt);
            continue;
        } else {
            required(rewrite::sample_descriptions(stsd))?;
            copy_track(&mut input, &mut media, &track, stbl, cancel)?
        };
        let minf = required(replace(minf, &[(b"stbl", table_bytes)]))?;
        let mdia = required(replace(mdia, &[(b"minf", minf)]))?;
        let rebuilt = required(replace(item.data, &[(b"mdia", mdia)]))?;
        atom(&mut moov, b"trak", &rebuilt);
    }
    if !encoded {
        return Err(invalid());
    }
    let size = media.size;
    let mut prefix = Vec::new();
    atom(&mut prefix, b"ftyp", b"isom\0\0\x02\0isomiso2avc1mp41");
    let base = (prefix.len() + 8 + 16 + moov.len()) as u64;
    if base + size > MAX_OUTPUT_BYTES {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    required(rewrite::shift_chunks(&mut moov, base, 0..=size))?;
    atom(&mut prefix, b"moov", &moov);
    rewrite::check_canceled(cancel)?;
    file.rewind()?;
    file.write_all(&prefix)?;
    file.write_all(b"\0\0\0\x01mdat")?;
    file.write_all(&(size + 16).to_be_bytes())?;
    media.file.rewind()?;
    rewrite::copy(&mut media.file, file, size, cancel)?;
    Ok(true)
}

#[cfg(test)]
#[path = "../../../../../tests/plain-libs/unit/media/isobmff/samples/transcode.rs"]
mod tests;
