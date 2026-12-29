use std::convert::TryFrom;
use std::error::Error;
use std::fmt;
use std::num::NonZeroU16;
use std::str::FromStr;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StatusCode(NonZeroU16);
pub struct InvalidStatusCode {
    _priv: (),
}
impl StatusCode {
    #[inline]
    pub const fn from_u16(src: u16) -> Result<StatusCode, InvalidStatusCode> {
        if let 100..=999 = src {
            if let Some(code) = NonZeroU16::new(src) {
                return Ok(StatusCode(code));
            }
        }
        Err(InvalidStatusCode::new())
    }
    pub fn from_bytes(src: &[u8]) -> Result<StatusCode, InvalidStatusCode> {
        if src.len() != 3 {
            return Err(InvalidStatusCode::new());
        }
        let a = src[0].wrapping_sub(b'0') as u16;
        let b = src[1].wrapping_sub(b'0') as u16;
        let c = src[2].wrapping_sub(b'0') as u16;
        if a == 0 || a > 9 || b > 9 || c > 9 {
            return Err(InvalidStatusCode::new());
        }
        let status = (a * 100) + (b * 10) + c;
        NonZeroU16::new(status)
            .map(StatusCode)
            .ok_or_else(InvalidStatusCode::new)
    }
    #[inline]
    pub const fn as_u16(&self) -> u16 {
        self.0.get()
    }
    #[inline]
    pub fn as_str(&self) -> &str {
        std::str::from_utf8(self.as_bytes()).unwrap()
    }
    #[inline]
    pub(crate) fn as_bytes(&self) -> &[u8] {
        &self.as_bytes_with_space()[..3]
    }
    #[inline]
    pub(crate) fn as_bytes_with_space(&self) -> &[u8; 4] {
        &CODE_DIGITS[usize::from(self.as_u16())]
    }
    pub fn canonical_reason(&self) -> Option<&'static str> {
        canonical_reason(self.0.get())
    }
    #[inline]
    pub fn is_informational(&self) -> bool {
        (100..200).contains(&self.0.get())
    }
    #[inline]
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.0.get())
    }
    #[inline]
    pub fn is_redirection(&self) -> bool {
        (300..400).contains(&self.0.get())
    }
    #[inline]
    pub fn is_client_error(&self) -> bool {
        (400..500).contains(&self.0.get())
    }
    #[inline]
    pub fn is_server_error(&self) -> bool {
        (500..600).contains(&self.0.get())
    }
}
impl fmt::Debug for StatusCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.0, f)
    }
}
impl fmt::Display for StatusCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} {}",
            u16::from(*self),
            self.canonical_reason().unwrap_or("<unknown status code>")
        )
    }
}
impl Default for StatusCode {
    #[inline]
    fn default() -> StatusCode {
        StatusCode::OK
    }
}
impl PartialEq<u16> for StatusCode {
    #[inline]
    fn eq(&self, other: &u16) -> bool {
        self.as_u16() == *other
    }
}
impl PartialEq<StatusCode> for u16 {
    #[inline]
    fn eq(&self, other: &StatusCode) -> bool {
        *self == other.as_u16()
    }
}
impl From<StatusCode> for u16 {
    #[inline]
    fn from(status: StatusCode) -> u16 {
        status.0.get()
    }
}
impl FromStr for StatusCode {
    type Err = InvalidStatusCode;
    fn from_str(s: &str) -> Result<StatusCode, InvalidStatusCode> {
        StatusCode::from_bytes(s.as_ref())
    }
}
impl From<&StatusCode> for StatusCode {
    #[inline]
    fn from(t: &StatusCode) -> Self {
        t.to_owned()
    }
}
impl TryFrom<&[u8]> for StatusCode {
    type Error = InvalidStatusCode;
    #[inline]
    fn try_from(t: &[u8]) -> Result<Self, Self::Error> {
        StatusCode::from_bytes(t)
    }
}
impl TryFrom<&str> for StatusCode {
    type Error = InvalidStatusCode;
    #[inline]
    fn try_from(t: &str) -> Result<Self, Self::Error> {
        t.parse()
    }
}
impl TryFrom<u16> for StatusCode {
    type Error = InvalidStatusCode;
    #[inline]
    fn try_from(t: u16) -> Result<Self, Self::Error> {
        StatusCode::from_u16(t)
    }
}
macro_rules! status_codes { ($($(#[$docs : meta]) * ($num : expr , $konst : ident , $phrase : expr) ;) +) => { impl StatusCode { $($(#[$docs]) * pub const $konst : StatusCode = StatusCode (NonZeroU16::new($num).unwrap()) ;) + } fn canonical_reason (num : u16) -> Option <&'static str > { match num { $($num => Some ($phrase) ,) + _ => None } } } }
status_codes! { (100 , CONTINUE , "Continue") ; (101 , SWITCHING_PROTOCOLS , "Switching Protocols") ; (102 , PROCESSING , "Processing") ; (103 , EARLY_HINTS , "Early Hints") ; (200 , OK , "OK") ; (201 , CREATED , "Created") ; (202 , ACCEPTED , "Accepted") ; (203 , NON_AUTHORITATIVE_INFORMATION , "Non Authoritative Information") ; (204 , NO_CONTENT , "No Content") ; (205 , RESET_CONTENT , "Reset Content") ; (206 , PARTIAL_CONTENT , "Partial Content") ; (207 , MULTI_STATUS , "Multi-Status") ; (208 , ALREADY_REPORTED , "Already Reported") ; (226 , IM_USED , "IM Used") ; (300 , MULTIPLE_CHOICES , "Multiple Choices") ; (301 , MOVED_PERMANENTLY , "Moved Permanently") ; (302 , FOUND , "Found") ; (303 , SEE_OTHER , "See Other") ; (304 , NOT_MODIFIED , "Not Modified") ; (305 , USE_PROXY , "Use Proxy") ; (307 , TEMPORARY_REDIRECT , "Temporary Redirect") ; (308 , PERMANENT_REDIRECT , "Permanent Redirect") ; (400 , BAD_REQUEST , "Bad Request") ; (401 , UNAUTHORIZED , "Unauthorized") ; (402 , PAYMENT_REQUIRED , "Payment Required") ; (403 , FORBIDDEN , "Forbidden") ; (404 , NOT_FOUND , "Not Found") ; (405 , METHOD_NOT_ALLOWED , "Method Not Allowed") ; (406 , NOT_ACCEPTABLE , "Not Acceptable") ; (407 , PROXY_AUTHENTICATION_REQUIRED , "Proxy Authentication Required") ; (408 , REQUEST_TIMEOUT , "Request Timeout") ; (409 , CONFLICT , "Conflict") ; (410 , GONE , "Gone") ; (411 , LENGTH_REQUIRED , "Length Required") ; (412 , PRECONDITION_FAILED , "Precondition Failed") ; (413 , PAYLOAD_TOO_LARGE , "Payload Too Large") ; (414 , URI_TOO_LONG , "URI Too Long") ; (415 , UNSUPPORTED_MEDIA_TYPE , "Unsupported Media Type") ; (416 , RANGE_NOT_SATISFIABLE , "Range Not Satisfiable") ; (417 , EXPECTATION_FAILED , "Expectation Failed") ; (418 , IM_A_TEAPOT , "I'm a teapot") ; (421 , MISDIRECTED_REQUEST , "Misdirected Request") ; (422 , UNPROCESSABLE_ENTITY , "Unprocessable Entity") ; (423 , LOCKED , "Locked") ; (424 , FAILED_DEPENDENCY , "Failed Dependency") ; (425 , TOO_EARLY , "Too Early") ; (426 , UPGRADE_REQUIRED , "Upgrade Required") ; (428 , PRECONDITION_REQUIRED , "Precondition Required") ; (429 , TOO_MANY_REQUESTS , "Too Many Requests") ; (431 , REQUEST_HEADER_FIELDS_TOO_LARGE , "Request Header Fields Too Large") ; (451 , UNAVAILABLE_FOR_LEGAL_REASONS , "Unavailable For Legal Reasons") ; (500 , INTERNAL_SERVER_ERROR , "Internal Server Error") ; (501 , NOT_IMPLEMENTED , "Not Implemented") ; (502 , BAD_GATEWAY , "Bad Gateway") ; (503 , SERVICE_UNAVAILABLE , "Service Unavailable") ; (504 , GATEWAY_TIMEOUT , "Gateway Timeout") ; (505 , HTTP_VERSION_NOT_SUPPORTED , "HTTP Version Not Supported") ; (506 , VARIANT_ALSO_NEGOTIATES , "Variant Also Negotiates") ; (507 , INSUFFICIENT_STORAGE , "Insufficient Storage") ; (508 , LOOP_DETECTED , "Loop Detected") ; (510 , NOT_EXTENDED , "Not Extended") ; (511 , NETWORK_AUTHENTICATION_REQUIRED , "Network Authentication Required") ; }
impl InvalidStatusCode {
    const fn new() -> InvalidStatusCode {
        InvalidStatusCode { _priv: () }
    }
}
impl fmt::Debug for InvalidStatusCode {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("InvalidStatusCode").finish()
    }
}
impl fmt::Display for InvalidStatusCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid status code")
    }
}
impl Error for InvalidStatusCode {}
const CODE_DIGITS: [[u8; 4]; 1000] = {
    let mut digits = [[0; 4]; 1000];
    let mut i = 0;
    while i < digits.len() {
        digits[i] = [
            b'0' + (i / 100) as u8,
            b'0' + (i / 10 % 10) as u8,
            b'0' + (i % 10) as u8,
            b' ',
        ];
        i += 1;
    }
    digits
};
