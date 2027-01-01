//! Groups the test files `tests/forge_*.rs` into a few test programs (D-2165). As a program
//! each, they were 1,700 copies of the engine: 80 GB without debug information.
//!
//! Every such file becomes a module of one of the programs `suite_<n>` (`tests/suites/`),
//! so a new file is picked up by existing. Any other file in `tests/` must be a `[[test]]`
//! in Cargo.toml; the build fails on one that isn't, so no test is ever silently left out.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

const SUITES: usize = 8;

/// FNV-1a. A file's program depends only on its name, so adding one rebuilds one program.
fn suite_of(name: &str) -> usize {
    let hash = name.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    ((hash >> 32) % SUITES as u64) as usize
}

fn main() {
    println!("cargo::rerun-if-changed=tests");
    println!("cargo::rerun-if-changed=Cargo.toml");
    println!("cargo::rerun-if-changed=build.rs");
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("set by cargo"));
    let manifest = fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");

    let mut files: Vec<PathBuf> = fs::read_dir(root.join("tests"))
        .expect("tests/")
        .map(|e| e.expect("an entry of tests/").path())
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();

    let mut suites = vec![String::new(); SUITES];
    for file in &files {
        let name = file.file_stem().and_then(|s| s.to_str()).expect("UTF-8");
        if name.starts_with("forge_") {
            let path: &Path = file;
            writeln!(suites[suite_of(name)], "#[path = {path:?}]\nmod {name};").expect("a String");
        } else {
            assert!(
                manifest.contains(&format!("path = \"tests/{name}.rs\"")),
                "tests/{name}.rs is in no test program: add a [[test]] for it to \
                 crates/harness/Cargo.toml, or name it forge_*.rs"
            );
        }
    }
    for (n, modules) in suites.iter().enumerate() {
        fs::write(out.join(format!("suite_{n}.rs")), modules).expect("OUT_DIR is writable");
    }
}
