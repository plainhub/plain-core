// Adapted from oxideav-mpeg4video 0.1.12 for decoding (see SOURCE.json).
use crate::media::video_coding::mpeg4::motion::MotionVector;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldPmvBank {
    pmv: [MotionVector; 4],
    fcodes: [u8; 2],
}
impl Default for FieldPmvBank {
    fn default() -> Self {
        FieldPmvBank {
            pmv: [MotionVector { x: 0, y: 0 }; 4],
            fcodes: [0; 2],
        }
    }
}
pub const PMV_TOP_FWD: usize = 0;
pub const PMV_BOT_FWD: usize = 1;
pub const PMV_TOP_BWD: usize = 2;
pub const PMV_BOT_BWD: usize = 3;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldMvDirection {
    pub top: MotionVector,
    pub bottom: MotionVector,
}
#[inline]
fn reconstruct_field_component(pmv: MotionVector, mvd: MotionVector, fcode: u8) -> MotionVector {
    let (x, y_field) = (pmv.x + mvd.x, pmv.y / 2 + mvd.y);
    if fcode == 0 {
        return MotionVector { x, y: 2 * y_field };
    }
    let f = 1i32 << (fcode.clamp(1, 7) - 1);
    let (low, high, range) = (-32 * f, 32 * f - 1, 64 * f);
    let reduce = |mut v: i32| {
        if v < low {
            v += range;
        }
        if v > high {
            v -= range;
        }
        v
    };
    MotionVector {
        x: reduce(x),
        y: 2 * reduce(y_field),
    }
}
impl FieldPmvBank {
    pub fn with_fcodes(vop_fcode_forward: u8, vop_fcode_backward: u8) -> Self {
        FieldPmvBank {
            pmv: [MotionVector { x: 0, y: 0 }; 4],
            fcodes: [vop_fcode_forward, vop_fcode_backward],
        }
    }
    pub fn reset_row(&mut self) {
        self.pmv = [MotionVector { x: 0, y: 0 }; 4];
    }
    pub fn get(&self, slot: usize) -> MotionVector {
        self.pmv[slot]
    }
    pub fn set_frame_forward(&mut self, mv: MotionVector) {
        self.pmv[PMV_TOP_FWD] = mv;
        self.pmv[PMV_BOT_FWD] = mv;
    }
    pub fn set_frame_backward(&mut self, mv: MotionVector) {
        self.pmv[PMV_TOP_BWD] = mv;
        self.pmv[PMV_BOT_BWD] = mv;
    }
    pub fn field_forward(
        &mut self,
        mvd_top: MotionVector,
        mvd_bot: MotionVector,
    ) -> FieldMvDirection {
        let top = reconstruct_field_component(self.pmv[PMV_TOP_FWD], mvd_top, self.fcodes[0]);
        let bottom = reconstruct_field_component(self.pmv[PMV_BOT_FWD], mvd_bot, self.fcodes[0]);
        self.pmv[PMV_TOP_FWD] = top;
        self.pmv[PMV_BOT_FWD] = bottom;
        FieldMvDirection { top, bottom }
    }
    pub fn field_backward(
        &mut self,
        mvd_top: MotionVector,
        mvd_bot: MotionVector,
    ) -> FieldMvDirection {
        let top = reconstruct_field_component(self.pmv[PMV_TOP_BWD], mvd_top, self.fcodes[1]);
        let bottom = reconstruct_field_component(self.pmv[PMV_BOT_BWD], mvd_bot, self.fcodes[1]);
        self.pmv[PMV_TOP_BWD] = top;
        self.pmv[PMV_BOT_BWD] = bottom;
        FieldMvDirection { top, bottom }
    }
    pub fn field_bidirectional(
        &mut self,
        mvd: [MotionVector; 4],
    ) -> (FieldMvDirection, FieldMvDirection) {
        for (k, (slot, mvd_k)) in self.pmv.iter_mut().zip(mvd.iter()).enumerate() {
            *slot = reconstruct_field_component(*slot, *mvd_k, self.fcodes[k / 2]);
        }
        (
            FieldMvDirection {
                top: self.pmv[PMV_TOP_FWD],
                bottom: self.pmv[PMV_BOT_FWD],
            },
            FieldMvDirection {
                top: self.pmv[PMV_TOP_BWD],
                bottom: self.pmv[PMV_BOT_BWD],
            },
        )
    }
}
