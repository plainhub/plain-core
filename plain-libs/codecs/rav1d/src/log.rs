use std::fmt;
use std::io::{stderr, Write};

#[derive(Clone, Default)]
pub(crate) struct Rav1dLogger;

pub trait Rav1dLog {
    fn write_fmt(&self, args: fmt::Arguments);
}

impl Rav1dLog for Option<Rav1dLogger> {
    fn write_fmt(&self, args: fmt::Arguments) {
        if self.is_some() {
            stderr().write_fmt(args).unwrap();
        }
    }
}
