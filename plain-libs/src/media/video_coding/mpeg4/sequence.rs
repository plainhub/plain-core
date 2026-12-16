// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::frame_decode::{
    FrameDecodeError, PVopMbContent, SGmcMbContent, assemble_b_vop_frame, assemble_p_vop_frame,
    assemble_s_gmc_vop_frame,
};
use crate::media::video_coding::mpeg4::framestore::{DecodedFrame, FrameStore};
use crate::media::video_coding::mpeg4::reconstruct::ReconstructedMacroblock;
use crate::media::video_coding::mpeg4::warp::WarpGeometry;
#[derive(Debug, Default)]
pub struct SequenceDecoder {
    store: FrameStore,
    pending_anchor: Option<DecodedFrame>,
    reference_override: Option<DecodedFrame>,
}
impl SequenceDecoder {
    pub fn set_reference_override(&mut self, reference: Option<DecodedFrame>) {
        self.reference_override = reference;
    }
    fn forward_chain<T>(&mut self, assemble: impl FnOnce(&FrameStore) -> T) -> T {
        match self.reference_override.take() {
            Some(reference) => {
                let mut selected = FrameStore::new();
                selected.push_anchor(reference);
                assemble(&selected)
            }
            None => assemble(&self.store),
        }
    }
    #[inline]
    pub fn store(&self) -> &FrameStore {
        &self.store
    }
    pub fn push_i_vop(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        macroblocks: &[ReconstructedMacroblock],
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        self.push_i_vop_depth(mb_width, mb_height, macroblocks, 8)
    }
    pub fn push_i_vop_depth(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        macroblocks: &[ReconstructedMacroblock],
        bits_per_pixel: u32,
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        let expected = mb_width * mb_height;
        if macroblocks.len() != expected {
            return Err(FrameDecodeError::MacroblockCountMismatch {
                supplied: macroblocks.len(),
                expected,
            });
        }
        let mut frame = DecodedFrame::with_bit_depth(
            mb_width * 16,
            mb_height * 16,
            crate::media::video_coding::mpeg4::vop::VopCodingType::I,
            bits_per_pixel,
        )?;
        for (idx, mb) in macroblocks.iter().enumerate() {
            frame.blit_macroblock(idx % mb_width, idx / mb_width, mb)?;
        }
        Ok(self.accept_anchor(frame))
    }

    pub fn push_reconstructed_anchor(&mut self, frame: DecodedFrame) -> Vec<DecodedFrame> {
        self.accept_anchor(frame)
    }
    pub fn push_p_vop(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        entries: &[PVopMbContent],
        vop_rounding_type: u8,
        sample_mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
        bits_per_pixel: u32,
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        let frame = self.forward_chain(|chain| {
            assemble_p_vop_frame(
                chain,
                mb_width,
                mb_height,
                entries,
                vop_rounding_type,
                sample_mode,
                bits_per_pixel,
            )
        })?;
        Ok(self.accept_anchor(frame))
    }
    pub fn push_p_vop_obmc(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        entries: &[PVopMbContent],
        vop_rounding_type: u8,
        bits_per_pixel: u32,
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        let frame = self.forward_chain(|chain| {
            crate::media::video_coding::mpeg4::frame_decode::assemble_p_vop_frame_obmc(
                chain,
                mb_width,
                mb_height,
                entries,
                vop_rounding_type,
                bits_per_pixel,
            )
        })?;
        Ok(self.accept_anchor(frame))
    }

    pub fn push_s_gmc_vop(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        entries: &[SGmcMbContent],
        geometry: &WarpGeometry,
        vop_rounding_type: u8,
        sample_mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
        bits_per_pixel: u32,
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        let frame = self.forward_chain(|chain| {
            assemble_s_gmc_vop_frame(
                chain,
                mb_width,
                mb_height,
                entries,
                geometry,
                vop_rounding_type,
                sample_mode,
                bits_per_pixel,
            )
        })?;
        Ok(self.accept_anchor(frame))
    }
    pub fn push_b_vop(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        entries: &[crate::media::video_coding::mpeg4::bvop_mv::BVopMbTexturedDecode],
        vop_rounding_type: u8,
        sample_mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
        bits_per_pixel: u32,
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        let frame = assemble_b_vop_frame(
            &self.store,
            mb_width,
            mb_height,
            entries,
            vop_rounding_type,
            sample_mode,
            bits_per_pixel,
        )?;
        Ok(vec![frame])
    }

    pub fn push_b_vop_interlaced(
        &mut self,
        mb_width: usize,
        mb_height: usize,
        entries: &[crate::media::video_coding::mpeg4::bvop_mv::BVopInterlacedTexturedDecode],
        vop_rounding_type: u8,
        progressive_mode: crate::media::video_coding::mpeg4::bvop_prediction::BVopSampleMode,
        field_mode: crate::media::video_coding::mpeg4::bvop_field_motion::FieldSampleMode,
        bits_per_pixel: u32,
    ) -> Result<Vec<DecodedFrame>, FrameDecodeError> {
        let frame =
            crate::media::video_coding::mpeg4::frame_decode::assemble_b_vop_interlaced_frame(
                &self.store,
                mb_width,
                mb_height,
                entries,
                vop_rounding_type,
                progressive_mode,
                field_mode,
                bits_per_pixel,
            )?;
        Ok(vec![frame])
    }
    pub fn flush(&mut self) -> Vec<DecodedFrame> {
        match self.pending_anchor.take() {
            Some(f) => vec![f],
            None => Vec::new(),
        }
    }
    fn accept_anchor(&mut self, frame: DecodedFrame) -> Vec<DecodedFrame> {
        self.store.push_anchor(frame.clone());
        let mut out = Vec::new();
        if let Some(prev) = self.pending_anchor.take() {
            out.push(prev);
        }
        self.pending_anchor = Some(frame);
        out
    }
}
