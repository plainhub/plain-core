// Adapted from h264r-common 0.2.0 for in-process video conversion (see SOURCE.json).
use core::fmt;
pub type Result<T> = core::result::Result<T, Error>;
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidValue {
        field: &'static str,
        value: i64,
        reason: &'static str,
    },
    InvalidFrame {
        field: &'static str,
        value: usize,
        reason: &'static str,
    },
    InvalidState {
        operation: &'static str,
        reason: &'static str,
    },
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidValue {
                field,
                value,
                reason,
            } => write!(f, "invalid {field} = {value}: {reason}"),
            Self::InvalidFrame {
                field,
                value,
                reason,
            } => write!(f, "invalid frame {field} = {value}: {reason}"),
            Self::InvalidState { operation, reason } => {
                write!(f, "invalid state for {operation}: {reason}")
            }
        }
    }
}
impl std::error::Error for Error {}
