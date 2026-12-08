//! A zip archive of stored (uncompressed) entries, for `dev bundle`.
//!
//! The bundle goes to a group maintainer, who may open it on Windows or a Mac by
//! double-click, so it is a zip rather than a tar. Writing stored entries needs
//! only the zip records and CRC-32, which keeps a compression crate out of the
//! dependency tree; the bundle caps its size instead (`bundle::MAX_TOTAL`), so
//! neither the 65,535 entries nor the 4 GiB offsets of a zip without the Zip64
//! extension are ever reached, and `finish` refuses rather than write a broken
//! archive if they were.
//!
//! Names are UTF-8 (general-purpose flag bit 11) with `/` separators, and every
//! entry is a regular file of mode 0644, made on Unix (version made by 3.0), so
//! `unzip` restores no executable bit from a `run.sh` a maintainer opens.

use sayuki_core::{Result, SayukiError};

const LOCAL_HEADER: u32 = 0x0403_4b50;
const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_CENTRAL_DIRECTORY: u32 = 0x0605_4b50;
/// Version 2.0: what a stored entry with a UTF-8 name needs.
const VERSION_NEEDED: u16 = 20;
/// Made on Unix (3), by zip version 3.0 (30), so the external attributes are a
/// Unix mode.
const VERSION_MADE_BY: u16 = (3 << 8) | 30;
const UTF8_NAMES: u16 = 1 << 11;
const STORED: u16 = 0;
const REGULAR_FILE_0644: u32 = 0o100_644 << 16;

struct Entry {
    name: String,
    crc: u32,
    size: u32,
    offset: u32,
}

/// An archive built in memory; `finish` returns its bytes.
pub struct ZipWriter {
    bytes: Vec<u8>,
    entries: Vec<Entry>,
    /// MS-DOS time and date of every entry: the bundle's own time.
    time: u16,
    date: u16,
}

impl ZipWriter {
    /// `unix_seconds` is the time the entries carry, as seconds since 1970 in UTC.
    pub fn new(unix_seconds: u64) -> Self {
        let (time, date) = dos_time(unix_seconds);
        Self {
            bytes: Vec::new(),
            entries: Vec::new(),
            time,
            date,
        }
    }

    pub fn add(&mut self, name: &str, contents: &[u8]) -> Result<()> {
        let too_large = || SayukiError::new("the bundle grew past what a zip without Zip64 holds");
        let size = u32::try_from(contents.len()).map_err(|_| too_large())?;
        let offset = u32::try_from(self.bytes.len()).map_err(|_| too_large())?;
        let name_length = u16::try_from(name.len()).map_err(|_| too_large())?;
        let crc = crc32(contents);
        let header = &mut self.bytes;
        put32(header, LOCAL_HEADER);
        put16(header, VERSION_NEEDED);
        put16(header, UTF8_NAMES);
        put16(header, STORED);
        put16(header, self.time);
        put16(header, self.date);
        put32(header, crc);
        put32(header, size);
        put32(header, size);
        put16(header, name_length);
        put16(header, 0);
        header.extend_from_slice(name.as_bytes());
        header.extend_from_slice(contents);
        self.entries.push(Entry {
            name: name.to_string(),
            crc,
            size,
            offset,
        });
        Ok(())
    }

    /// How many bytes the archive holds so far, without its central directory.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn finish(mut self) -> Result<Vec<u8>> {
        let too_large = || SayukiError::new("the bundle grew past what a zip without Zip64 holds");
        let count = u16::try_from(self.entries.len()).map_err(|_| too_large())?;
        let start = u32::try_from(self.bytes.len()).map_err(|_| too_large())?;
        for entry in &self.entries {
            let out = &mut self.bytes;
            put32(out, CENTRAL_HEADER);
            put16(out, VERSION_MADE_BY);
            put16(out, VERSION_NEEDED);
            put16(out, UTF8_NAMES);
            put16(out, STORED);
            put16(out, self.time);
            put16(out, self.date);
            put32(out, entry.crc);
            put32(out, entry.size);
            put32(out, entry.size);
            // The name fitted in a local header, so its length fits here.
            put16(out, entry.name.len() as u16);
            put16(out, 0); // extra field
            put16(out, 0); // comment
            put16(out, 0); // disk number
            put16(out, 0); // internal attributes
            put32(out, REGULAR_FILE_0644);
            put32(out, entry.offset);
            out.extend_from_slice(entry.name.as_bytes());
        }
        let size = u32::try_from(self.bytes.len())
            .map_err(|_| too_large())?
            .saturating_sub(start);
        let out = &mut self.bytes;
        put32(out, END_OF_CENTRAL_DIRECTORY);
        put16(out, 0); // this disk
        put16(out, 0); // the disk the central directory starts on
        put16(out, count);
        put16(out, count);
        put32(out, size);
        put32(out, start);
        put16(out, 0); // comment
        Ok(self.bytes)
    }
}

/// The entries of an archive `ZipWriter` wrote, as names and contents, each
/// checked against its CRC. It reads only what this module writes (stored
/// entries, no Zip64); the tests read bundles back through it.
pub fn entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let broken =
        |what: &str| SayukiError::new(format!("not a bundle this SayukiClus wrote: {what}"));
    let end = bytes
        .len()
        .checked_sub(22)
        .filter(|&end| read32(bytes, end) == Some(END_OF_CENTRAL_DIRECTORY))
        .ok_or_else(|| broken("no end of central directory"))?;
    let count = read16(bytes, end + 10).ok_or_else(|| broken("short end record"))? as usize;
    let mut at = read32(bytes, end + 16).ok_or_else(|| broken("short end record"))? as usize;
    let mut found = Vec::with_capacity(count);
    for _ in 0..count {
        if read32(bytes, at) != Some(CENTRAL_HEADER) {
            return Err(broken("a central directory entry is missing"));
        }
        let field = |offset: usize| read32(bytes, at + offset).map(|value| value as usize);
        let short = |offset: usize| read16(bytes, at + offset).map(usize::from);
        let (Some(crc), Some(size), Some(name_length), Some(offset)) =
            (field(16), field(24), short(28), field(42))
        else {
            return Err(broken("a short central directory entry"));
        };
        let name = bytes
            .get(at + 46..at + 46 + name_length)
            .ok_or_else(|| broken("a name runs past the end"))?;
        let name = String::from_utf8(name.to_vec()).map_err(|_| broken("a name is not UTF-8"))?;
        let local_name_length =
            read16(bytes, offset + 26).ok_or_else(|| broken("a short local header"))? as usize;
        let data_start = offset + 30 + local_name_length;
        let data = bytes
            .get(data_start..data_start + size)
            .ok_or_else(|| broken("an entry runs past the end"))?;
        if crc32(data) as usize != crc {
            return Err(broken(&format!("{name} fails its CRC")));
        }
        found.push((name, data.to_vec()));
        at += 46 + name_length;
    }
    Ok(found)
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}

fn read16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn read32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// CRC-32 as zip uses it: the reflected polynomial 0xEDB88320, starting from and
/// finishing with all bits inverted.
fn crc32(data: &[u8]) -> u32 {
    let table: [u32; 256] = std::array::from_fn(|index| {
        (0..8).fold(index as u32, |crc, _| {
            if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            }
        })
    });
    !data.iter().fold(!0u32, |crc, &byte| {
        table[((crc ^ u32::from(byte)) & 0xFF) as usize] ^ (crc >> 8)
    })
}

/// MS-DOS time and date: two-second resolution, years from 1980. A time before
/// 1980 is written as 1980-01-01 00:00.
fn dos_time(unix_seconds: u64) -> (u16, u16) {
    let days = unix_seconds / 86_400;
    let seconds = unix_seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    if year < 1980 {
        return (0, (1 << 5) | 1);
    }
    let time = ((seconds / 3600) << 11) | (((seconds % 3600) / 60) << 5) | ((seconds % 60) / 2);
    let date = ((year - 1980).min(127) << 9) | (month << 5) | day;
    (time as u16, date as u16)
}

/// The proleptic Gregorian date of a day counted from 1970-01-01 (Howard
/// Hinnant's `civil_from_days`, for days on or after the epoch).
fn civil_from_days(days: u64) -> (u64, u64, u64) {
    let shifted = days + 719_468;
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc_matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn dates_are_civil_and_dos() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        // 2026-12-08 is day 20,795.
        assert_eq!(civil_from_days(20_795), (2026, 12, 8));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        let (time, date) = dos_time(20_795 * 86_400 + 3 * 3600 + 25 * 60 + 41);
        assert_eq!(date, ((2026 - 1980) << 9) | (12 << 5) | 8);
        assert_eq!(time, (3 << 11) | (25 << 5) | 20);
        assert_eq!(dos_time(0), (0, (1 << 5) | 1));
    }

    #[test]
    fn an_archive_reads_back_entry_for_entry() {
        let mut zip = ZipWriter::new(1_800_000_000);
        zip.add("bundle/README.txt", b"hello\n").unwrap();
        zip.add("bundle/.sayuki/dft/c002/run.log", &[0u8, 1, 2, 255])
            .unwrap();
        zip.add("bundle/empty", b"").unwrap();
        zip.add("bundle/名前.txt", "ü".as_bytes()).unwrap();
        let bytes = zip.finish().unwrap();
        let read = entries(&bytes).unwrap();
        assert_eq!(read.len(), 4);
        assert_eq!(
            read[0],
            ("bundle/README.txt".to_string(), b"hello\n".to_vec())
        );
        assert_eq!(read[1].1, vec![0u8, 1, 2, 255]);
        assert_eq!(read[2].1, Vec::<u8>::new());
        assert_eq!(read[3].0, "bundle/名前.txt");
        let mut damaged = bytes.clone();
        damaged[30 + "bundle/README.txt".len()] ^= 1;
        assert!(entries(&damaged).unwrap_err().to_string().contains("CRC"));
        assert!(entries(b"not a zip").is_err());
    }
}
