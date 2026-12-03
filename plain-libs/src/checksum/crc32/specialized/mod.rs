core::cfg_select! {
    all(target_feature = "sse2", any(target_arch = "x86", target_arch = "x86_64")) => {
        mod pclmulqdq;
        pub use self::pclmulqdq::State;
    }
    target_arch = "aarch64" => {
        mod aarch64;
        pub use self::aarch64::State;
    }
    _ => {
        #[derive(Clone)]
        pub enum State {}
        impl State {
            pub fn new(_: u32) -> Option<Self> { None }
            pub fn update(&mut self, _: &[u8]) { match *self {} }
            pub fn finalize(self) -> u32 { match self {} }
            pub fn reset(&mut self) { match *self {} }
        }
    }
}
