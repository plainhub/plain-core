use crate::regex_engine::aho::{
    packed::{pattern::Patterns, rabinkarp::RabinKarp, teddy},
    util::search::{Match, Span},
};
use std::sync::Arc;
const PATTERN_LIMIT: usize = 128;
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum MatchKind {
    LeftmostFirst,
    LeftmostLongest,
}
impl Default for MatchKind {
    fn default() -> MatchKind {
        MatchKind::LeftmostFirst
    }
}
#[derive(Clone, Debug)]
pub struct Config {
    kind: MatchKind,
}
impl Default for Config {
    fn default() -> Config {
        Config::new()
    }
}
impl Config {
    pub fn new() -> Config {
        Config {
            kind: MatchKind::LeftmostFirst,
        }
    }
    pub fn builder(&self) -> Builder {
        Builder::from_config(self.clone())
    }
    pub fn match_kind(&mut self, kind: MatchKind) -> &mut Config {
        self.kind = kind;
        self
    }
}
#[derive(Clone, Debug)]
pub struct Builder {
    config: Config,
    inert: bool,
    patterns: Patterns,
}
impl Builder {
    pub fn new() -> Builder {
        Builder::from_config(Config::new())
    }
    fn from_config(config: Config) -> Builder {
        Builder {
            config,
            inert: false,
            patterns: Patterns::new(),
        }
    }
    pub fn build(&self) -> Option<Searcher> {
        if self.inert || self.patterns.is_empty() {
            return None;
        }
        let mut patterns = self.patterns.clone();
        patterns.set_match_kind(self.config.kind);
        let patterns = Arc::new(patterns);
        let rabinkarp = RabinKarp::new(&patterns);
        let teddy = teddy::Searcher::new(&patterns)?;
        Some(Searcher {
            patterns,
            rabinkarp,
            teddy,
        })
    }
    pub fn add<P: AsRef<[u8]>>(&mut self, pattern: P) -> &mut Builder {
        if self.inert {
            return self;
        } else if self.patterns.len() >= PATTERN_LIMIT {
            self.inert = true;
            self.patterns.reset();
            return self;
        }
        assert!(self.patterns.len() <= core::u16::MAX as usize);
        let pattern = pattern.as_ref();
        if pattern.is_empty() {
            self.inert = true;
            self.patterns.reset();
            return self;
        }
        self.patterns.add(pattern);
        self
    }
    pub fn extend<I, P>(&mut self, patterns: I) -> &mut Builder
    where
        I: IntoIterator<Item = P>,
        P: AsRef<[u8]>,
    {
        for p in patterns {
            self.add(p);
        }
        self
    }
    pub fn len(&self) -> usize {
        self.patterns.len()
    }
    pub fn minimum_len(&self) -> usize {
        self.patterns.minimum_len()
    }
}
impl Default for Builder {
    fn default() -> Builder {
        Builder::new()
    }
}
#[derive(Clone, Debug)]
pub struct Searcher {
    patterns: Arc<Patterns>,
    rabinkarp: RabinKarp,
    teddy: teddy::Searcher,
}
impl Searcher {
    #[inline]
    pub fn find_in<B: AsRef<[u8]>>(&self, haystack: B, span: Span) -> Option<Match> {
        let haystack = haystack.as_ref();
        if haystack[span].len() < self.teddy.minimum_len() {
            self.rabinkarp.find_at(&haystack[..span.end], span.start)
        } else {
            self.teddy.find(&haystack[..span.end], span.start)
        }
    }
    #[inline]
    pub fn memory_usage(&self) -> usize {
        self.patterns.memory_usage()
            + self.rabinkarp.memory_usage()
            + self.teddy.memory_usage()
    }
}
