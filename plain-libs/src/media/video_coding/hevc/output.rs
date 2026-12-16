// Adapted from rust_h265 0.4.1 for in-process video conversion (see SOURCE.json).
use crate::media::video_coding::hevc::decoder::Frame;
use crate::media::video_coding::hevc::sps::Sps;
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug)]
pub(crate) struct OutputLimits {
    max_num_reorder: usize,
    max_latency_pictures: Option<u32>,
    max_dec_pic_buffering: usize,
}
impl OutputLimits {
    pub(crate) fn from_sps(sps: &Sps) -> Self {
        let reorder = sps.sps_max_num_reorder_pics;
        let plus1 = sps.sps_max_latency_increase_plus1;
        Self {
            max_num_reorder: reorder as usize,
            max_latency_pictures: (plus1 != 0).then(|| reorder.saturating_add(plus1 - 1)),
            max_dec_pic_buffering: sps.sps_max_dec_pic_buffering_minus1 as usize + 1,
        }
    }
}
struct Waiting {
    poc: i32,
    slot: Frame,
    latency: u32,
}
#[derive(Default)]
pub(crate) struct OutputQueue {
    waiting: Vec<Waiting>,
    ready: VecDeque<Frame>,
}
impl OutputQueue {
    fn bump(&mut self) -> bool {
        let Some(i) = (0..self.waiting.len()).min_by_key(|&i| self.waiting[i].poc) else {
            return false;
        };
        let w = self.waiting.remove(i);
        self.ready.push_back(w.slot);
        true
    }
    fn latency_exceeded(&self, limits: &OutputLimits) -> bool {
        limits
            .max_latency_pictures
            .is_some_and(|max| self.waiting.iter().any(|w| w.latency >= max))
    }
    pub(crate) fn output_all(&mut self) {
        while self.bump() {}
    }
    pub(crate) fn start_new_sequence(&mut self, no_output_of_prior_pics: bool) {
        if no_output_of_prior_pics {
            self.waiting.clear();
        } else {
            self.output_all();
        }
    }
    pub(crate) fn before_picture(
        &mut self,
        limits: &OutputLimits,
        referenced: usize,
        is_referenced: impl Fn(i32) -> bool,
    ) {
        loop {
            let waiting_only = self
                .waiting
                .iter()
                .filter(|w| !is_referenced(w.poc))
                .count();
            let fullness = referenced + waiting_only;
            let must_bump = self.waiting.len() > limits.max_num_reorder
                || self.latency_exceeded(limits)
                || fullness >= limits.max_dec_pic_buffering;
            if !must_bump || !self.bump() {
                break;
            }
        }
    }
    pub(crate) fn after_picture(&mut self, limits: &OutputLimits, frame: Option<Frame>) {
        let entry = frame.map(|f| (f.pic_order_cnt, f));
        self.add_picture(limits, entry);
    }
    fn add_picture(&mut self, limits: &OutputLimits, entry: Option<(i32, Frame)>) {
        if let Some((poc, slot)) = entry {
            for w in &mut self.waiting {
                if w.poc > poc {
                    w.latency += 1;
                }
            }
            self.waiting.push(Waiting {
                poc,
                slot,
                latency: 0,
            });
        }
        while (self.waiting.len() > limits.max_num_reorder || self.latency_exceeded(limits))
            && self.bump()
        {}
    }
    pub(crate) fn pop(&mut self) -> Option<Frame> {
        self.ready.pop_front()
    }
}
