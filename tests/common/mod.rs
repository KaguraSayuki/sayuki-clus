use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub mod generate;

pub fn temp_dir(name: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir().join(format!(
        "sayuki-clus-{}-{}-{}",
        std::process::id(),
        stamp,
        name
    ));
    fs::create_dir_all(&path).unwrap();
    path
}

pub fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_sayukiclus")
}

// Project doctor looks stage programs up in PATH, so a test about project wiring
// needs them to exist. These stubs are empty files: the lookup only tests for a
// file, and nothing runs them unless a test passes --probe-executables.
fn write_stub_programs(dir: &Path, programs: &[&str]) -> PathBuf {
    let stubs = dir.join("stub-bin");
    fs::create_dir_all(&stubs).unwrap();
    for program in programs {
        fs::write(stubs.join(program), "").unwrap();
    }
    stubs
}

// Each integration target compiles this module, so a target that uses only one of
// these two helpers would otherwise warn about the other.
#[allow(dead_code)]
pub fn path_with_stub_programs(dir: &Path, programs: &[&str]) -> OsString {
    let existing = env::var_os("PATH").unwrap_or_default();
    let mut paths = vec![write_stub_programs(dir, programs)];
    paths.extend(env::split_paths(&existing));
    env::join_paths(paths).unwrap()
}

// For tests that need a program missing whatever the machine has installed.
#[allow(dead_code)]
pub fn path_with_only_stub_programs(dir: &Path, programs: &[&str]) -> OsString {
    OsString::from(write_stub_programs(dir, programs))
}
