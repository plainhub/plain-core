// Adapted from h264r-encoder 0.2.0 for in-process video conversion (see SOURCE.json).
#[derive(Debug, Default)]
pub struct RateController {
    complexity: f64,
}
impl RateController {
    pub fn choose_qp(&mut self, satd: u64, key: bool) -> u8 {
        let c = (satd.max(1) as f64).powf(0.6);
        self.complexity = if self.complexity == 0.0 {
            c
        } else {
            0.85 * self.complexity + 0.15 * c
        };
        let delta = 6.0 * (c / self.complexity).clamp(0.5, 2.0).log2();
        ((if key { 21.0 } else { 23.0 }) + delta).round() as u8
    }
}
