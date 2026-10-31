mod common;

use common::{bin, temp_dir};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

// What Windows Notepad saves, uploaded unchanged. "中" in GBK is D6 D0, which has no
// UTF-8 reading, and a byte-order mark and CRLF arrive together.
const BOM: &[u8] = b"\xEF\xBB\xBF";
const XYZ: &str = "3\nE=-1.0\nO 0 0 0\nH 0 0 0.96\nH 0.93 0 -0.24\n3\nE=-1.1\nO 0 0 0\nH 0 0 0.97\nH 0.94 0 -0.24\n";

fn crlf(text: &str) -> Vec<u8> {
    text.replace('\n', "\r\n").into_bytes()
}

fn isostat(dir: &Path, args: &[&str]) -> Output {
    Command::new(bin())
        .current_dir(dir)
        .arg("isostat")
        .args(args)
        .arg("-q")
        .output()
        .unwrap()
}

fn with_task(name: &str, task: &[u8]) -> Output {
    let dir = temp_dir(name);
    fs::write(dir.join("isomers.xyz"), XYZ).unwrap();
    fs::write(dir.join("task.toml"), task).unwrap();
    isostat(&dir, &["--config", "task.toml"])
}

#[test]
fn config_with_a_byte_order_mark_and_crlf_is_read() {
    let mut task = BOM.to_vec();
    task.extend(crlf("[isostat]\nenergy_window = 3.0\n"));
    let output = with_task("bom-config", &task);
    assert!(output.status.success(), "{:?}", output);
}

#[test]
fn config_with_a_gbk_comment_is_read() {
    let mut task = b"[isostat]\n# ".to_vec();
    task.extend([0xD6, 0xD0]);
    task.extend(b"\nenergy_window = 3.0\n");
    let output = with_task("gbk-config", &task);
    assert!(output.status.success(), "{:?}", output);
}

#[test]
fn config_saved_as_notepad_unicode_is_read() {
    let mut task = vec![0xFF, 0xFE];
    for unit in "[isostat]\nenergy_window = 3.0\n".encode_utf16() {
        task.extend(unit.to_le_bytes());
    }
    let output = with_task("utf16-config", &task);
    assert!(output.status.success(), "{:?}", output);
}

#[test]
fn a_gbk_value_is_refused_with_its_line_number() {
    let mut task = b"[isostat]\nenergy_window = 3.0\ninput = \"".to_vec();
    task.extend([0xD6, 0xD0]);
    task.extend(b".xyz\"\n");
    let output = with_task("gbk-value", &task);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("task.toml:3"), "{stderr}");
    assert!(stderr.contains("UTF-8"), "{stderr}");
}

#[test]
fn xyz_with_a_byte_order_mark_is_read() {
    let dir = temp_dir("bom-xyz");
    let mut xyz = BOM.to_vec();
    xyz.extend(crlf(XYZ));
    fs::write(dir.join("isomers.xyz"), xyz).unwrap();
    let output = isostat(&dir, &[]);
    assert!(output.status.success(), "{:?}", output);
}

#[test]
fn a_gjf_with_a_gbk_title_is_found_by_a_project() {
    let dir = temp_dir("gbk-gjf");
    let init = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(init.status.success());
    let mut gjf = b"# opt\r\n\r\n".to_vec();
    gjf.extend([0xD6, 0xD0]);
    gjf.extend(crlf("\n\n0 1\nO 0 0 0\nH 0 0 0.96\nH 0.93 0 -0.24\n\n"));
    fs::write(dir.join("job/water.gjf"), gjf).unwrap();

    let output = Command::new(bin())
        .current_dir(dir.join("job"))
        .arg("check")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("candidate coordinate input"), "{stderr}");
    assert!(stderr.contains("water.gjf"), "{stderr}");
}

#[test]
fn a_coordinate_file_that_cannot_be_read_is_named_instead_of_ignored() {
    let dir = temp_dir("unreadable-gjf");
    let init = Command::new(bin())
        .current_dir(&dir)
        .args(["new", "job"])
        .output()
        .unwrap();
    assert!(init.status.success());
    fs::write(dir.join("job/water.gjf"), "# opt\n\nno coordinates\n").unwrap();

    let output = Command::new(bin())
        .current_dir(dir.join("job"))
        .arg("check")
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("water.gjf was found but could not be read"),
        "{stderr}"
    );
    assert!(!stderr.contains("place a .xyz"), "{stderr}");
}
