//! Reads the lines appended to a log since the last read.

use std::{
    io::{BufRead as _, BufReader, Seek as _, SeekFrom},
    path::Path,
};

/// How far a log was read. A line without its end is left for the next read.
#[derive(Debug, Default)]
pub struct Tail {
    offset: u64,
}

impl Tail {
    /// Start a large, previously unknown log at a whole line near its end.
    pub fn recent(path: &Path, limit: u64) -> Option<Self> {
        let mut file = std::fs::File::open(path).ok()?;
        let mut offset = file.metadata().ok()?.len().saturating_sub(limit);
        if offset > 0 {
            file.seek(SeekFrom::Start(offset - 1)).ok()?;
            offset = offset - 1 + BufReader::new(file).skip_until(b'\n').ok()? as u64;
        }
        Some(Self { offset })
    }

    /// Passes each new whole line to `line`. False when the file shrank: it was rewritten, nothing
    /// is read and the next call starts over.
    pub fn read(&mut self, path: &Path, mut line: impl FnMut(&str)) -> bool {
        // Asked of the file itself: a folder listing keeps the old size while the writer has it open.
        let Ok(mut file) = std::fs::File::open(path) else { return true };
        let len = file.metadata().map_or(self.offset, |m| m.len());
        if len < self.offset {
            self.offset = 0;
            return false;
        }
        if len == self.offset || file.seek(SeekFrom::Start(self.offset)).is_err() {
            return true;
        }
        let mut reader = BufReader::with_capacity(1 << 16, file);
        let mut bytes = Vec::new();
        while let Ok(read) = reader.read_until(b'\n', &mut bytes) {
            if bytes.last() != Some(&b'\n') {
                break;
            }
            self.offset += read as u64;
            line(String::from_utf8_lossy(&bytes).trim_end());
            bytes.clear();
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn a_bounded_start_reads_only_complete_lines() {
        let dir = crate::fsutil::TempDir::new("agents-recent-tail");
        let path = dir.0.join("log.jsonl");
        std::fs::write(&path, "first\nsecond\nlast\n").unwrap();
        for limit in [5, 7] {
            let mut lines = Vec::new();
            Tail::recent(&path, limit).unwrap().read(&path, |line| lines.push(line.to_owned()));
            assert_eq!(lines, ["last"]);
        }
    }

    #[test]
    fn only_whole_new_lines_are_read() {
        let dir = crate::fsutil::TempDir::new("agents-tail");
        let path = dir.0.join("log.jsonl");
        let mut tail = Tail::default();
        let read = |tail: &mut Tail| {
            let mut lines = Vec::new();
            let same = tail.read(&path, |line| lines.push(line.to_string()));
            (same, lines)
        };
        assert_eq!(read(&mut tail), (true, vec![]));
        std::fs::write(&path, "one\r\ntw").unwrap();
        assert_eq!(read(&mut tail), (true, vec!["one".into()]));
        let mut file = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        file.write_all(b"o\nthree\n").unwrap();
        // Read while the writer still has it open.
        assert_eq!(read(&mut tail), (true, vec!["two".into(), "three".into()]));
        assert_eq!(read(&mut tail), (true, vec![]));
        drop(file);
        std::fs::write(&path, "new\n").unwrap();
        assert_eq!(read(&mut tail), (false, vec![]));
        assert_eq!(read(&mut tail), (true, vec!["new".into()]));
    }
}
