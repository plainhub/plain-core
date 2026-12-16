// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::pixel::PixelData;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PictureReferenceStatus {
    UnusedForReference,
    ShortTerm,
    LongTerm,
}
#[derive(Debug, Clone, Default)]
pub struct SliceRefLists {
    pub pocs: [Vec<i32>; 2],
    pub is_long_term: [Vec<bool>; 2],
}
#[derive(Debug)]
pub enum PicturePlanes {
    U8([Vec<u8>; 3]),
    U16([Vec<u16>; 3]),
}
impl PicturePlanes {
    pub fn from_pixel_data(y: PixelData, u: PixelData, v: PixelData) -> Self {
        match (y, u, v) {
            (PixelData::U8(y), PixelData::U8(u), PixelData::U8(v)) => PicturePlanes::U8([y, u, v]),
            (PixelData::U16(y), PixelData::U16(u), PixelData::U16(v)) => {
                PicturePlanes::U16([y, u, v])
            }
            _ => panic!("planes of different sample types"),
        }
    }
}
#[derive(Debug)]
pub struct DecodedPicture {
    pub planes: PicturePlanes,
    pub width: u32,
    pub height: u32,
    pub poc: i32,
    reference_status: AtomicU8,
    pub output: AtomicBool,
    pub tab_mvf: Vec<crate::media::video_coding::hevc::cu_tree::MvField>,
    pub log2_min_pu_size: u8,
    pub min_pu_width: usize,
    pub log2_ctb_size: u8,
    pub y_stride: usize,
    pub uv_stride: usize,
    pub chroma_shift_w: u32,
    pub chroma_shift_h: u32,
    pub slice_ref_pic_list_pocs: OnceLock<Vec<(i32, SliceRefLists)>>,
    pub ctb_slice_addr: Vec<i32>,
}
impl DecodedPicture {
    pub fn new_with_mvf(
        y: PixelData,
        u: PixelData,
        v: PixelData,
        width: u32,
        height: u32,
        poc: i32,
        tab_mvf: Vec<crate::media::video_coding::hevc::cu_tree::MvField>,
        log2_min_pu_size: u8,
        min_pu_width: usize,
        log2_ctb_size: u8,
    ) -> Self {
        Self {
            planes: PicturePlanes::from_pixel_data(y, u, v),
            width,
            height,
            poc,
            reference_status: AtomicU8::new(PictureReferenceStatus::ShortTerm as u8),
            output: AtomicBool::new(false),
            tab_mvf,
            log2_min_pu_size,
            min_pu_width,
            log2_ctb_size,
            y_stride: width as usize,
            uv_stride: (width / 2) as usize,
            chroma_shift_w: 1,
            chroma_shift_h: 1,
            slice_ref_pic_list_pocs: OnceLock::new(),
            ctb_slice_addr: Vec::default(),
        }
    }
    pub fn ref_lists_at(&self, x: u32, y: u32) -> Option<&SliceRefLists> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let ctb = 1u32 << self.log2_ctb_size;
        let w_ctbs = self.width.div_ceil(ctb);
        let rs = ((y / ctb) * w_ctbs + x / ctb) as usize;
        let addr = self.ctb_slice_addr.get(rs)?;
        self.slice_ref_pic_list_pocs
            .get()?
            .iter()
            .find(|(a, _)| a == addr)
            .map(|(_, l)| l)
    }
    pub fn mark(&self, status: PictureReferenceStatus) {
        self.reference_status.store(status as u8, Ordering::Relaxed);
    }
    pub fn reference_status(&self) -> PictureReferenceStatus {
        match self.reference_status.load(Ordering::Relaxed) {
            0 => PictureReferenceStatus::UnusedForReference,
            1 => PictureReferenceStatus::ShortTerm,
            _ => PictureReferenceStatus::LongTerm,
        }
    }
    pub fn is_output(&self) -> bool {
        self.output.load(Ordering::Relaxed)
    }
    pub fn set_output(&self) {
        self.output.store(true, Ordering::Relaxed);
    }
    pub fn is_reference(&self) -> bool {
        !matches!(
            self.reference_status(),
            PictureReferenceStatus::UnusedForReference
        )
    }
}
#[derive(Debug, Default)]
pub struct DecodedPictureBuffer {
    pictures: Vec<Arc<DecodedPicture>>,
}
impl DecodedPictureBuffer {
    pub fn clear(&mut self) {
        self.pictures.clear();
    }
    pub fn insert(&mut self, pic: Arc<DecodedPicture>) {
        self.pictures.push(pic);
    }
    pub fn len(&self) -> usize {
        self.pictures.len()
    }
    pub fn find_by_poc(&self, poc: i32) -> Option<Arc<DecodedPicture>> {
        self.pictures.iter().find(|p| p.poc == poc).cloned()
    }
    pub fn find_st_ref(&self, poc: i32) -> Option<Arc<DecodedPicture>> {
        self.pictures
            .iter()
            .find(|p| p.poc == poc && p.reference_status() == PictureReferenceStatus::ShortTerm)
            .cloned()
    }
    pub fn unmark_all_references(&self) {
        for p in &self.pictures {
            p.mark(PictureReferenceStatus::UnusedForReference);
        }
    }
    pub fn cleanup_unused(&mut self) -> std::vec::Drain<'_, Arc<DecodedPicture>> {
        let mut kept = 0;
        for i in 0..self.pictures.len() {
            let p = &self.pictures[i];
            if p.is_reference() || !p.is_output() {
                self.pictures.swap(kept, i);
                kept += 1;
            }
        }
        self.pictures.drain(kept..)
    }
    pub fn pictures(&self) -> &[Arc<DecodedPicture>] {
        &self.pictures
    }
}
#[derive(Debug, Default, Clone)]
pub struct ReferencePictureSets {
    pub st_curr_before: Vec<i32>,
    pub st_curr_after: Vec<i32>,
    pub st_foll: Vec<i32>,
    pub lt_curr: Vec<i32>,
    pub lt_foll: Vec<i32>,
    pub lt_poc_msb_present: Vec<bool>,
}
impl ReferencePictureSets {
    pub fn num_poc_total_curr(&self) -> usize {
        self.st_curr_before.len() + self.st_curr_after.len() + self.lt_curr.len()
    }
}
pub fn build_ref_pic_list_temp0(
    rps: &ReferencePictureSets,
    num_rps_curr_temp_list: usize,
) -> Vec<i32> {
    build_ref_pic_list_temp(
        &[&rps.st_curr_before, &rps.st_curr_after, &rps.lt_curr],
        num_rps_curr_temp_list,
    )
}
pub fn build_ref_pic_list_temp1(
    rps: &ReferencePictureSets,
    num_rps_curr_temp_list: usize,
) -> Vec<i32> {
    build_ref_pic_list_temp(
        &[&rps.st_curr_after, &rps.st_curr_before, &rps.lt_curr],
        num_rps_curr_temp_list,
    )
}
fn build_ref_pic_list_temp(sub_lists: &[&Vec<i32>], target_len: usize) -> Vec<i32> {
    let mut out: Vec<i32> = Vec::with_capacity(target_len);
    if target_len == 0 {
        return out;
    }
    let total_in_sub_lists: usize = sub_lists.iter().map(|s| s.len()).sum();
    if total_in_sub_lists == 0 {
        return out;
    }
    while out.len() < target_len {
        for sub in sub_lists {
            for poc in sub.iter() {
                if out.len() >= target_len {
                    break;
                }
                out.push(*poc);
            }
            if out.len() >= target_len {
                break;
            }
        }
    }
    out
}
pub fn apply_ref_pic_list_modification(
    temp_list: &[i32],
    modification_flag: bool,
    list_entry: &[u32],
    num_active: usize,
) -> Result<Vec<i32>, crate::media::video_coding::hevc::error::DecodeError> {
    let mut out: Vec<i32> = Vec::with_capacity(num_active);
    if modification_flag {
        if list_entry.len() < num_active {
            return Err(
                crate::media::video_coding::hevc::error::DecodeError::InvalidSyntax(
                    "ref_pic_list_modification has fewer entries than active ref count",
                ),
            );
        }
        for &idx in list_entry.iter().take(num_active) {
            let idx = idx as usize;
            if idx >= temp_list.len() {
                return Err(
                    crate::media::video_coding::hevc::error::DecodeError::InvalidSyntax(
                        "list_entry index out of temp list bounds",
                    ),
                );
            }
            out.push(temp_list[idx]);
        }
    } else {
        if temp_list.len() < num_active {
            return Err(
                crate::media::video_coding::hevc::error::DecodeError::InvalidSyntax(
                    "temp list shorter than active ref count",
                ),
            );
        }
        out.extend_from_slice(&temp_list[..num_active]);
    }
    Ok(out)
}
pub fn resolve_ref_pics(
    dpb: &DecodedPictureBuffer,
    pocs: &[i32],
    current: Option<&Arc<DecodedPicture>>,
) -> Result<Vec<Arc<DecodedPicture>>, crate::media::video_coding::hevc::error::DecodeError> {
    let candidates = |poc: i32| {
        dpb.pictures()
            .iter()
            .filter(move |p| p.poc == poc && !current.is_some_and(|c| Arc::ptr_eq(c, p)))
    };
    let mut out: Vec<Arc<DecodedPicture>> = Vec::with_capacity(pocs.len());
    for &poc in pocs {
        let pic = candidates(poc)
            .find(|p| p.reference_status() == PictureReferenceStatus::ShortTerm)
            .or_else(|| {
                candidates(poc).find(|p| p.reference_status() == PictureReferenceStatus::LongTerm)
            })
            .or_else(|| candidates(poc).next());
        match pic {
            Some(p) => out.push(Arc::clone(p)),
            None => {
                return Err(
                    crate::media::video_coding::hevc::error::DecodeError::InvalidSyntax(
                        "reference picture POC not present in DPB",
                    ),
                );
            }
        }
    }
    Ok(out)
}
