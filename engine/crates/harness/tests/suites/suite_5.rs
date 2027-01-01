//! One of the programs that `tests/forge_*.rs` are grouped into: see `build.rs`.
#![allow(clippy::duplicate_mod)] // several files share `tests/knowledge`

include!(concat!(env!("OUT_DIR"), "/suite_5.rs"));
