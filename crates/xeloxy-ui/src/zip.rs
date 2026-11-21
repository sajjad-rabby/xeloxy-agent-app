//! A small ZIP writer.
//!
//! The profile export is a ZIP file. The app does not carry a compression
//! library for it, so the files are stored rather than compressed: a
//! profile is mostly text and small databases, and a stored file can be
//! read by anything that opens a ZIP.
//!
//! The format is the ordinary one. Every file gets a local header and its
//! data, the central directory lists them all, and an end record closes
//! the archive. The checksum is the CRC-32 the format asks for.

use std::io::{self, Write};
use std::path::Path;
use std::sync::OnceLock;

/// The signature at the start of a local file header.
const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
/// The signature at the start of a central directory entry.
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
/// The signature at the start of the end of central directory record.
const END_SIGNATURE: u32 = 0x0605_4b50;
/// The version of the format the writer produces.
const VERSION: u16 = 20;
/// The flag that says the name is written as UTF-8.
const UTF8_FLAG: u16 = 0x0800;
/// The method that says the file is stored rather than compressed.
const STORED: u16 = 0;

/// The CRC-32 of a run of bytes.
///
/// This is the checksum the ZIP format uses: the reflected CRC-32 with the
/// polynomial 0xEDB88320, which is the same one PNG and gzip use.
pub fn crc32(bytes: &[u8]) -> u32 {
    let table = table();
    let mut crc = 0xFFFF_FFFFu32;
    for byte in bytes {
        crc = (crc >> 8) ^ table[((crc ^ *byte as u32) & 0xFF) as usize];
    }
    !crc
}

/// The table the checksum is worked out from.
///
/// It is worked out once and kept, because the export walks over every
/// byte of the profile and the table would otherwise be built for every
/// byte.
fn table() -> &'static [u32; 256] {
    static TABLE: OnceLock<[u32; 256]> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut table = [0u32; 256];
        for (index, slot) in table.iter_mut().enumerate() {
            let mut value = index as u32;
            for _ in 0..8 {
                let mask = (value & 1).wrapping_neg();
                value = (value >> 1) ^ (0xEDB8_8320 & mask);
            }
            *slot = value;
        }
        table
    })
}

/// One file in the archive.
struct Entry {
    /// The name inside the archive, with forward slashes.
    name: String,
    /// The checksum of the data.
    crc: u32,
    /// How many bytes the data is.
    size: u32,
    /// Where the local header starts.
    offset: u32,
    /// The time of day the file carries.
    time: u16,
    /// The day the file carries.
    date: u16,
}

/// Writes a ZIP file.
pub struct ZipWriter {
    file: io::BufWriter<std::fs::File>,
    /// How many bytes have been written, which is where the next file starts.
    offset: u32,
    /// The files written so far.
    entries: Vec<Entry>,
}

impl ZipWriter {
    /// Start a new archive at `path`.
    pub fn create(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        Ok(Self {
            file: io::BufWriter::new(std::fs::File::create(path)?),
            offset: 0,
            entries: Vec::new(),
        })
    }

    /// Add a file from disk.
    ///
    /// The name inside the archive is the one given, not the name of the
    /// file on disk, so the archive keeps the shape of the profile.
    pub fn add_file(&mut self, name: &str, source: &Path) -> io::Result<u64> {
        let bytes = std::fs::read(source)?;
        let stamp = std::fs::metadata(source)
            .and_then(|meta| meta.modified())
            .unwrap_or_else(|_| std::time::SystemTime::now());
        self.add_bytes(name, &bytes, stamp)
    }

    /// Add a run of bytes.
    pub fn add_bytes(
        &mut self,
        name: &str,
        bytes: &[u8],
        stamp: std::time::SystemTime,
    ) -> io::Result<u64> {
        let (time, date) = dos_time(stamp);
        let crc = crc32(bytes);
        let size = u32::try_from(bytes.len()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the file is too large for a ZIP",
            )
        })?;
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len()).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                "the name is too long for a ZIP",
            )
        })?;

        let offset = self.offset;
        let mut header = Vec::with_capacity(30 + name_bytes.len());
        header.extend_from_slice(&LOCAL_SIGNATURE.to_le_bytes());
        header.extend_from_slice(&VERSION.to_le_bytes());
        header.extend_from_slice(&UTF8_FLAG.to_le_bytes());
        header.extend_from_slice(&STORED.to_le_bytes());
        header.extend_from_slice(&time.to_le_bytes());
        header.extend_from_slice(&date.to_le_bytes());
        header.extend_from_slice(&crc.to_le_bytes());
        header.extend_from_slice(&size.to_le_bytes());
        header.extend_from_slice(&size.to_le_bytes());
        header.extend_from_slice(&name_len.to_le_bytes());
        header.extend_from_slice(&0u16.to_le_bytes());
        header.extend_from_slice(name_bytes);

        self.file.write_all(&header)?;
        self.file.write_all(bytes)?;
        self.offset = self
            .offset
            .checked_add(header.len() as u32)
            .and_then(|value| value.checked_add(size))
            .ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "the archive is too large")
            })?;

        self.entries.push(Entry {
            name: name.to_string(),
            crc,
            size,
            offset,
            time,
            date,
        });
        Ok(bytes.len() as u64)
    }

    /// Write the central directory and close the archive.
    ///
    /// The number of bytes the archive holds is returned, so the caller can
    /// say how big the export is.
    pub fn finish(mut self) -> io::Result<u64> {
        let directory_start = self.offset;
        for entry in &self.entries {
            let name_bytes = entry.name.as_bytes();
            let name_len = u16::try_from(name_bytes.len()).unwrap_or(u16::MAX);
            let mut header = Vec::with_capacity(46 + name_bytes.len());
            header.extend_from_slice(&CENTRAL_SIGNATURE.to_le_bytes());
            header.extend_from_slice(&VERSION.to_le_bytes());
            header.extend_from_slice(&VERSION.to_le_bytes());
            header.extend_from_slice(&UTF8_FLAG.to_le_bytes());
            header.extend_from_slice(&STORED.to_le_bytes());
            header.extend_from_slice(&entry.time.to_le_bytes());
            header.extend_from_slice(&entry.date.to_le_bytes());
            header.extend_from_slice(&entry.crc.to_le_bytes());
            header.extend_from_slice(&entry.size.to_le_bytes());
            header.extend_from_slice(&entry.size.to_le_bytes());
            header.extend_from_slice(&name_len.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u32.to_le_bytes());
            header.extend_from_slice(&entry.offset.to_le_bytes());
            header.extend_from_slice(name_bytes);
            self.file.write_all(&header)?;
            self.offset = self.offset.saturating_add(header.len() as u32);
        }
        let directory_size = self.offset.saturating_sub(directory_start);
        let count = u16::try_from(self.entries.len()).unwrap_or(u16::MAX);

        let mut end = Vec::with_capacity(22);
        end.extend_from_slice(&END_SIGNATURE.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        end.extend_from_slice(&count.to_le_bytes());
        end.extend_from_slice(&count.to_le_bytes());
        end.extend_from_slice(&directory_size.to_le_bytes());
        end.extend_from_slice(&directory_start.to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        self.file.write_all(&end)?;
        self.file.flush()?;
        Ok(u64::from(self.offset) + end.len() as u64)
    }
}

/// The time of day and the day a file carries in a ZIP.
///
/// The format counts from 1980 and has no room for a year before it, so a
/// file older than that is written as 1980.
fn dos_time(stamp: std::time::SystemTime) -> (u16, u16) {
    use chrono::{Datelike, Timelike};
    let seconds = stamp
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0);
    let moment = chrono::DateTime::from_timestamp(seconds, 0)
        .unwrap_or_else(|| chrono::DateTime::from_timestamp(0, 0).expect("the epoch is a time"));
    let year = moment.year().max(1980);
    let time = ((moment.hour() as u16) << 11)
        | ((moment.minute() as u16) << 5)
        | ((moment.second() as u16) / 2);
    let date =
        (((year - 1980) as u16) << 9) | ((moment.month() as u16) << 5) | (moment.day() as u16);
    (time, date)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checksum of a known run of bytes.
    ///
    /// The value is the one every ZIP tool gives for the same bytes, so an
    /// archive written here opens anywhere.
    #[test]
    fn the_checksum_is_the_one_the_format_asks_for() {
        assert_eq!(crc32(b""), 0x0000_0000);
        assert_eq!(crc32(b"a"), 0xE8B7_BE43);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    /// An archive holds the files it was given, with their names.
    #[test]
    fn an_archive_holds_the_files_it_was_given() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile.zip");

        let mut writer = ZipWriter::create(&path).unwrap();
        writer
            .add_bytes(
                "config/profile.json",
                b"{\"name\":\"Sajjad\"}",
                std::time::SystemTime::now(),
            )
            .unwrap();
        writer
            .add_bytes(
                "memory/wiki/note.md",
                b"# A note",
                std::time::SystemTime::now(),
            )
            .unwrap();
        writer.finish().unwrap();

        let raw = std::fs::read(&path).unwrap();
        assert_eq!(&raw[0..4], &LOCAL_SIGNATURE.to_le_bytes());
        assert!(raw
            .windows(4)
            .any(|window| window == CENTRAL_SIGNATURE.to_le_bytes()));
        assert!(raw
            .windows(4)
            .any(|window| window == END_SIGNATURE.to_le_bytes()));
        for name in ["config/profile.json", "memory/wiki/note.md"] {
            assert!(
                raw.windows(name.len())
                    .any(|window| window == name.as_bytes()),
                "the archive holds {name}"
            );
        }
    }

    /// The central directory says where every file is and what it holds.
    #[test]
    fn the_directory_lists_every_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile.zip");

        let mut writer = ZipWriter::create(&path).unwrap();
        writer
            .add_bytes("one.txt", b"first", std::time::SystemTime::now())
            .unwrap();
        writer
            .add_bytes("two.txt", b"second", std::time::SystemTime::now())
            .unwrap();
        writer.finish().unwrap();

        let raw = std::fs::read(&path).unwrap();
        let directory = raw
            .windows(4)
            .enumerate()
            .filter(|(_, window)| *window == CENTRAL_SIGNATURE.to_le_bytes())
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        assert_eq!(directory.len(), 2, "the directory lists both files");

        /* The end record says how many files there are. */
        let end = raw
            .windows(4)
            .enumerate()
            .find(|(_, window)| *window == END_SIGNATURE.to_le_bytes())
            .map(|(index, _)| index)
            .expect("the archive ends with the end record");
        let count = u16::from_le_bytes([raw[end + 10], raw[end + 11]]);
        assert_eq!(count, 2);
    }

    /// The data of a file is the data that was put in.
    #[test]
    fn the_data_is_the_data_that_was_put_in() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("profile.zip");
        let payload = b"the quick brown fox";

        let mut writer = ZipWriter::create(&path).unwrap();
        writer
            .add_bytes("note.txt", payload, std::time::SystemTime::now())
            .unwrap();
        writer.finish().unwrap();

        let raw = std::fs::read(&path).unwrap();
        let start = raw
            .windows(payload.len())
            .position(|window| window == payload)
            .expect("the data is in the archive");
        assert_eq!(&raw[start..start + payload.len()], payload);
    }

    /// A file on disk is added with the name the caller gives it.
    #[test]
    fn a_file_on_disk_is_added_under_the_given_name() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("settings.json");
        std::fs::write(&source, b"{\"theme\":\"dark\"}").unwrap();
        let path = dir.path().join("profile.zip");

        let mut writer = ZipWriter::create(&path).unwrap();
        let written = writer.add_file("config/settings.json", &source).unwrap();
        writer.finish().unwrap();

        assert_eq!(written, 16);
        let raw = std::fs::read(&path).unwrap();
        let name = "config/settings.json";
        assert!(raw
            .windows(name.len())
            .any(|window| window == name.as_bytes()));
    }

    /// An archive with nothing in it is still an archive.
    #[test]
    fn an_empty_archive_is_still_an_archive() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("empty.zip");

        let writer = ZipWriter::create(&path).unwrap();
        let size = writer.finish().unwrap();

        assert_eq!(size, 22);
        let raw = std::fs::read(&path).unwrap();
        assert_eq!(&raw[0..4], &END_SIGNATURE.to_le_bytes());
    }
}
