//! Reading files a person may have edited. Decoding (BOM, UTF-16, legacy code
//! pages) is `crate::text_file`; this module adds the read.

use std::fs;
use std::io;
use std::path::Path;

pub use sayuki_core::text_file::*;

pub fn read_user_text(path: impl AsRef<Path>) -> io::Result<UserText> {
    fs::read(path).map(|bytes| decode_user_text(&bytes))
}
