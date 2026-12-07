use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub mod generate;
pub mod job;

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
