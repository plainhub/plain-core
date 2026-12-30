use super::{ARBITRARY2, folded_multiply};
use crate::foldhash::{ARBITRARY1, ARBITRARY5};
pub(crate) fn gen_per_hasher_seed() -> u64 {
    let mut per_hasher_seed = 0;
    let stack_ptr = core::ptr::addr_of!(per_hasher_seed) as u64;
    per_hasher_seed = stack_ptr;
    {
        use core::sync::atomic::{AtomicUsize, Ordering};
        static PER_HASHER_NONDETERMINISM: AtomicUsize = AtomicUsize::new(0);
        let nondeterminism = PER_HASHER_NONDETERMINISM.load(Ordering::Relaxed) as u64;
        per_hasher_seed = folded_multiply(per_hasher_seed, ARBITRARY1 ^ nondeterminism);
        PER_HASHER_NONDETERMINISM.store(per_hasher_seed as usize, Ordering::Relaxed);
    }
    folded_multiply(per_hasher_seed, ARBITRARY2)
}
#[derive(Clone, Debug)]
pub struct SharedSeed {
    pub(crate) seeds: [u64; 6],
}
impl SharedSeed {
    pub const fn from_u64(seed: u64) -> Self {
        macro_rules! mix {
            ($x : expr) => {
                folded_multiply($x, ARBITRARY5)
            };
        }
        let seed_a = mix!(mix!(mix!(seed)));
        let seed_b = mix!(mix!(mix!(seed_a)));
        let seed_c = mix!(mix!(mix!(seed_b)));
        let seed_d = mix!(mix!(mix!(seed_c)));
        let seed_e = mix!(mix!(mix!(seed_d)));
        let seed_f = mix!(mix!(mix!(seed_e)));
        const FORCED_ONES: u64 = (1 << 63) | (1 << 31) | 1;
        Self {
            seeds: [
                seed_a | FORCED_ONES,
                seed_b | FORCED_ONES,
                seed_c | FORCED_ONES,
                seed_d | FORCED_ONES,
                seed_e | FORCED_ONES,
                seed_f | FORCED_ONES,
            ],
        }
    }
}

pub(super) static GLOBAL_SEED: std::sync::LazyLock<SharedSeed> =
    std::sync::LazyLock::new(generate_global_seed);

fn generate_global_seed() -> SharedSeed {
    let mix = |seed: u64, x: u64| folded_multiply(seed ^ x, ARBITRARY5);
    let mut seed = 0;
    let stack_ptr = &seed as *const _;
    let func_ptr = generate_global_seed;
    let static_ptr = &GLOBAL_SEED as *const _;
    seed = mix(seed, stack_ptr as usize as u64);
    seed = mix(seed, func_ptr as usize as u64);
    seed = mix(seed, static_ptr as usize as u64);
    SharedSeed::from_u64(seed)
}
