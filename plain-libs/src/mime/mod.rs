use std::error::Error;
use std::fmt;
use std::slice;
use std::str::FromStr;
mod parse;
#[derive(Clone)]
pub struct Mime {
    source: String,
    slash: usize,
    plus: Option<usize>,
    params: ParamSource,
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Name<'a> {
    source: &'a str,
    insensitive: bool,
}
#[derive(Debug)]
pub struct FromStrError {
    inner: parse::ParseError,
}
impl FromStrError {
    fn s(&self) -> &str {
        "mime parse error"
    }
}
impl fmt::Display for FromStrError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}: {}", self.s(), self.inner)
    }
}
impl Error for FromStrError {
    fn description(&self) -> &str {
        self.s()
    }
}
#[derive(Clone)]
enum ParamSource {
    Utf8(usize),
    Custom(usize, Vec<(Indexed, Indexed)>),
    None,
}
#[derive(Clone, Copy)]
struct Indexed(usize, usize);
impl Mime {
    #[inline]
    pub fn type_(&self) -> Name {
        Name {
            source: &self.source[..self.slash],
            insensitive: true,
        }
    }
    #[inline]
    pub fn subtype(&self) -> Name {
        let end = self
            .plus
            .unwrap_or_else(|| self.semicolon().unwrap_or(self.source.len()));
        Name {
            source: &self.source[self.slash + 1..end],
            insensitive: true,
        }
    }
    #[inline]
    pub fn suffix(&self) -> Option<Name> {
        let end = self.semicolon().unwrap_or(self.source.len());
        self.plus.map(|idx| Name {
            source: &self.source[idx + 1..end],
            insensitive: true,
        })
    }
    pub fn get_param<'a, N>(&'a self, attr: N) -> Option<Name<'a>>
    where
        N: PartialEq<Name<'a>>,
    {
        self.params().find(|e| attr == e.0).map(|e| e.1)
    }
    #[inline]
    pub fn params<'a>(&'a self) -> Params<'a> {
        let inner = match self.params {
            ParamSource::Utf8(_) => ParamsInner::Utf8,
            ParamSource::Custom(_, ref params) => ParamsInner::Custom {
                source: &self.source,
                params: params.iter(),
            },
            ParamSource::None => ParamsInner::None,
        };
        Params(inner)
    }

    #[inline]
    fn semicolon(&self) -> Option<usize> {
        match self.params {
            ParamSource::Utf8(i) | ParamSource::Custom(i, _) => Some(i),
            ParamSource::None => None,
        }
    }
}
impl FromStr for Mime {
    type Err = FromStrError;
    fn from_str(s: &str) -> Result<Mime, Self::Err> {
        parse::parse(s).map_err(|e| FromStrError { inner: e })
    }
}
impl AsRef<str> for Mime {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.source
    }
}
impl fmt::Debug for Mime {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(&self.source, f)
    }
}
impl fmt::Display for Mime {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(&self.source, f)
    }
}
fn name_eq_str(name: &Name, s: &str) -> bool {
    if name.insensitive {
        name.source.eq_ignore_ascii_case(s)
    } else {
        name.source == s
    }
}
impl<'a> Name<'a> {
    pub fn as_str(&self) -> &'a str {
        self.source
    }
}
impl<'a, 'b> PartialEq<&'b str> for Name<'a> {
    #[inline]
    fn eq(&self, other: &&'b str) -> bool {
        name_eq_str(self, *other)
    }
}
impl<'a, 'b> PartialEq<Name<'a>> for &'b str {
    #[inline]
    fn eq(&self, other: &Name<'a>) -> bool {
        name_eq_str(other, *self)
    }
}
impl<'a> AsRef<str> for Name<'a> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.source
    }
}
impl<'a> From<Name<'a>> for &'a str {
    #[inline]
    fn from(name: Name<'a>) -> &'a str {
        name.source
    }
}
impl<'a> fmt::Debug for Name<'a> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Debug::fmt(self.source, f)
    }
}
impl<'a> fmt::Display for Name<'a> {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self.source, f)
    }
}
enum ParamsInner<'a> {
    Utf8,
    Custom {
        source: &'a str,
        params: slice::Iter<'a, (Indexed, Indexed)>,
    },
    None,
}
pub struct Params<'a>(ParamsInner<'a>);
impl<'a> fmt::Debug for Params<'a> {
    fn fmt(&self, fmt: &mut fmt::Formatter) -> fmt::Result {
        fmt.debug_struct("Params").finish()
    }
}
impl<'a> Iterator for Params<'a> {
    type Item = (Name<'a>, Name<'a>);
    #[inline]
    fn next(&mut self) -> Option<(Name<'a>, Name<'a>)> {
        match self.0 {
            ParamsInner::Utf8 => {
                let value = (CHARSET, UTF_8);
                self.0 = ParamsInner::None;
                Some(value)
            }
            ParamsInner::Custom {
                source,
                ref mut params,
            } => params.next().map(|&(name, value)| {
                let name = Name {
                    source: &source[name.0..name.1],
                    insensitive: true,
                };
                let value = Name {
                    source: &source[value.0..value.1],
                    insensitive: name == CHARSET,
                };
                (name, value)
            }),
            ParamsInner::None => None,
        }
    }
    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        match self.0 {
            ParamsInner::Utf8 => (1, Some(1)),
            ParamsInner::Custom { ref params, .. } => params.size_hint(),
            ParamsInner::None => (0, Some(0)),
        }
    }
}
const fn name(source: &'static str) -> Name<'static> {
    Name {
        source,
        insensitive: true,
    }
}

pub const MULTIPART: Name<'static> = name("multipart");
pub const FORM_DATA: Name<'static> = name("form-data");
pub const BOUNDARY: Name<'static> = name("boundary");
const CHARSET: Name<'static> = name("charset");
const UTF_8: Name<'static> = name("utf-8");

pub const TEXT_PLAIN_UTF_8: &str = "text/plain; charset=utf-8";
pub const TEXT_HTML_UTF_8: &str = "text/html; charset=utf-8";
pub const APPLICATION_JSON: &str = "application/json";
pub const APPLICATION_OCTET_STREAM: &str = "application/octet-stream";
pub const APPLICATION_WWW_FORM_URLENCODED: &str = "application/x-www-form-urlencoded";

#[cfg(test)]
#[path = "../../../tests/plain-libs/unit/mime.rs"]
mod tests;
