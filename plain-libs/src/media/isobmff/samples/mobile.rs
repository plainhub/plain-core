use super::super::{atoms, child, rewrite, time_header, u32_at};
use super::{
    VideoTrack, avc,
    flat_tables::{atom, duration, replace, table, timing, words},
    hevc, invalid, required,
    tables::Classic,
    transcode::{MAX_SECONDS, Media, chunk},
};
use crate::media::video_coding::Speech;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    sync::atomic::AtomicBool,
};

pub(super) fn describe(stsd: &[u8]) -> Option<Option<avc::Config>> {
    let entries = atoms(stsd.get(8..)?)?;
    if u32_at(stsd, 0)? != 0 || u32_at(stsd, 4)? != 1 || entries.len() != 1 {
        return None;
    }
    let entry = &entries[0];
    match &entry.kind {
        b"avc1" => avc::read(stsd),
        b"hvc1" | b"hev1" => hevc::read(stsd),
        b"s263" | b"mp4v" => Some(Some(avc::Config {
            sample_entry: entry.kind,
            hevc_headers: Vec::new(),
            description: 1,
            width: u16::from_be_bytes(entry.data.get(24..26)?.try_into().ok()?).into(),
            height: u16::from_be_bytes(entry.data.get(26..28)?.try_into().ok()?).into(),
            length_size: 0,
            parameter_sets: Vec::new(),
        })),
        _ => Some(None),
    }
}

fn descriptor(mut data: &[u8], tag: u8) -> Option<&[u8]> {
    if *data.first()? != tag {
        return None;
    }
    data = &data[1..];
    let mut len = 0usize;
    for _ in 0..4 {
        let (&b, rest) = data.split_first()?;
        data = rest;
        len = len * 128 + usize::from(b & 127);
        if b & 128 == 0 {
            return data.get(..len);
        }
    }
    None
}

pub(super) fn visual_config(entry: &[u8]) -> Option<&[u8]> {
    let es = descriptor(child(entry.get(78..)?, b"esds")?.get(4..)?, 3)?;
    let flags = es.get(2)?;
    let mut data = es.get(3..)?;
    if flags & 128 != 0 {
        data = data.get(2..)?;
    }
    if flags & 64 != 0 {
        data = data.get(1 + usize::from(*data.first()?)..)?;
    }
    if flags & 32 != 0 {
        data = data.get(2..)?;
    }
    let config = descriptor(data, 4)?;
    if *config.first()? != 0x20 {
        return None;
    }
    descriptor(config.get(13..)?, 5)
}

fn aac_description(out: &mut Vec<u8>, rate: u32) {
    let mut entry = vec![0; 28];
    entry[7] = 1;
    entry[17] = 1;
    entry[19] = 16;
    entry[24..26].copy_from_slice(&(rate as u16).to_be_bytes());
    let index = if rate == 8000 { 11 } else { 8 };
    let asc = (2u16 << 11) | (index << 7) | (1 << 3);
    let mut esds = vec![0, 0, 0, 0, 3, 25, 0, 1, 0, 4, 17, 0x40, 0x15, 0, 3, 0];
    words(&mut esds, &[rate * 6, 0]);
    esds.extend([5, 2]);
    esds.extend(asc.to_be_bytes());
    esds.extend([6, 1, 2]);
    atom(&mut entry, b"esds", &esds);
    let mut description = Vec::new();
    atom(&mut description, b"mp4a", &entry);
    table(out, b"stsd", 0, 1, description);
}

pub(super) fn speech_track(
    input: &mut File,
    media: &mut Media,
    video: &VideoTrack,
    track: &[u8],
    wide: bool,
    cancel: &AtomicBool,
) -> io::Result<Vec<u8>> {
    let mdia = required(child(track, b"mdia"))?;
    let minf = required(child(mdia, b"minf"))?;
    let mdhd = required(child(mdia, b"mdhd"))?;
    let rate = if wide { 16000 } else { 8000 };
    if required(time_header(mdhd))?.0 != rate {
        return Err(invalid());
    }
    let index = required(child(minf, b"stbl").and_then(Classic::read))?;
    let start = media.size;
    let mut speech = Speech::new(wide);
    let mut sizes = Vec::new();
    let mut write = |bytes: &[u8]| {
        rewrite::check_canceled(cancel)?;
        words(&mut sizes, &[bytes.len() as u32]);
        media.write_all(bytes)
    };
    let mut pcm = 0u64;
    let mut packet = [0u8; 64 * 255];
    index.visit_ranges(1, |range| {
        rewrite::check_canceled(cancel)?;
        if !video.within_media(range.start, range.end) {
            return Err(invalid());
        }
        let data = required(
            packet.get_mut(..usize::try_from(range.end - range.start).map_err(|_| invalid())?),
        )?;
        input.seek(SeekFrom::Start(range.start))?;
        input.read_exact(data)?;
        pcm += speech.convert(data, &mut write)? as u64;
        if pcm > u64::from(rate) * MAX_SECONDS {
            return Err(invalid());
        }
        Ok(())
    })?;
    if pcm == 0 || pcm != index.timing.iter().map(|(n, t)| n * t).sum::<u64>() {
        return Err(invalid());
    }
    speech.finish(write)?;
    let count = (sizes.len() / 4) as u32;
    let mut tables = Vec::new();
    aac_description(&mut tables, rate);
    timing(&mut tables, b"stts", 0, &[(count, 1024)]);
    chunk(&mut tables, start, count);
    let mut stsz = Vec::new();
    words(&mut stsz, &[0, 0, count]);
    stsz.extend(sizes);
    atom(&mut tables, b"stsz", &stsz);
    let minf = required(replace(minf, &[(b"stbl", tables)]))?;
    let mdhd = required(duration(mdhd, 16, u64::from(count) * 1024))?;
    let mdia = required(replace(mdia, &[(b"mdhd", mdhd), (b"minf", minf)]))?;
    let mut rebuilt = required(replace(track, &[(b"mdia", mdia)]))?;
    if let Some(edts) = child(track, b"edts") {
        let mut elst = required(child(edts, b"elst"))?.to_vec();
        if u32_at(&elst, 0) != Some(0)
            || elst.len() as u64 != 8 + 12 * u64::from(required(u32_at(&elst, 4))?)
        {
            return Err(invalid());
        }
        for row in elst[8..].chunks_exact_mut(12) {
            let time = required(u32_at(row, 4))?;
            if time != u32::MAX {
                row[4..8].copy_from_slice(&required(time.checked_add(1024))?.to_be_bytes());
            }
        }
        rebuilt = required(replace(
            &rebuilt,
            &[(b"edts", required(replace(edts, &[(b"elst", elst)]))?)],
        ))?;
    } else {
        let tkhd = required(child(track, b"tkhd"))?;
        let ticks = match tkhd.first() {
            Some(0) => required(u32_at(tkhd, 20))?,
            Some(1) => {
                u32::try_from(required(super::super::u64_at(tkhd, 28))?).map_err(|_| invalid())?
            }
            _ => return Err(invalid()),
        };
        let mut row = Vec::new();
        words(&mut row, &[ticks, 1024, 0x10000]);
        let mut edit = Vec::new();
        table(&mut edit, b"elst", 0, 1, row);
        atom(&mut rebuilt, b"edts", &edit);
    }
    Ok(rebuilt)
}
