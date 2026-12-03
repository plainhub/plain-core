#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Rav1dError {
    EGeneric,
    EAGAIN,
    ENOMEM,
    EINVAL,
    ERANGE,
    ENOPROTOOPT,
}

pub type Rav1dResult<T = ()> = Result<T, Rav1dError>;
