pub use crate::regex_engine::aho::packed::api::{Builder, Config, MatchKind, Searcher};
mod api;
mod pattern;
mod rabinkarp;
mod teddy;
mod vector;
