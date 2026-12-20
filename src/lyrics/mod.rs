pub mod fetch;
pub mod lrclib;
pub mod parse;

// Re-exported for convenience; the UI reaches for these through `lyrics::parse`.
#[allow(unused_imports)]
pub use parse::{index_at, parse, LyricLine, INSTRUMENTAL};
