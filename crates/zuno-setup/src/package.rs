//! The NSIS package appended to this executable by `installer/build.ps1`:
//! `[package bytes][installed size: u64][package length: u64][MAGIC]`, both numbers little-endian.

use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const MAGIC: &[u8; 8] = b"ZUNOPACK";
const TRAILER: u64 = 24;

pub struct Package {
    exe: PathBuf,
    start: u64,
    length: u64,
    installed_size: u64,
}

impl Package {
    /// The package inside `exe`, or `None` when it carries none.
    pub fn open(exe: &Path) -> io::Result<Option<Self>> {
        let mut file = File::open(exe)?;
        let total = file.metadata()?.len();
        if total < TRAILER {
            return Ok(None);
        }
        file.seek(SeekFrom::Start(total - TRAILER))?;
        let mut trailer = [0u8; TRAILER as usize];
        file.read_exact(&mut trailer)?;
        if &trailer[16..] != MAGIC {
            return Ok(None);
        }
        let number = |from: usize| u64::from_le_bytes(trailer[from..from + 8].try_into().expect("8 bytes"));
        let (installed_size, length) = (number(0), number(8));
        let start = (total - TRAILER)
            .checked_sub(length)
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "damaged installer"))?;
        Ok(Some(Self { exe: exe.to_owned(), start, length, installed_size }))
    }

    /// Size of the installed program, in MB.
    pub fn size_mb(&self) -> u64 {
        self.installed_size.div_ceil(1 << 20)
    }

    /// Writes the package into `dir` and returns its path. A retry finds it already there.
    pub fn extract(&self, dir: &Path) -> io::Result<PathBuf> {
        let path = dir.join("package.exe");
        if path.exists() {
            return Ok(path);
        }
        let mut source = File::open(&self.exe)?;
        source.seek(SeekFrom::Start(self.start))?;
        let partial = dir.join("package.tmp");
        io::copy(&mut source.take(self.length), &mut File::create(&partial)?)?;
        std::fs::rename(&partial, &path)?;
        Ok(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, bytes: &[u8]) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("zuno-setup-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("setup.exe");
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn finds_and_extracts_the_appended_package() {
        let mut bytes = b"the window".to_vec();
        bytes.extend(b"the package");
        bytes.extend(3_000_000u64.to_le_bytes());
        bytes.extend(11u64.to_le_bytes());
        bytes.extend(MAGIC);
        let (dir, path) = file("full", &bytes);
        let package = Package::open(&path).unwrap().expect("a package");
        assert_eq!(package.size_mb(), 3);
        let extracted = package.extract(&dir).unwrap();
        assert_eq!(std::fs::read(&extracted).unwrap(), b"the package");
        assert_eq!(package.extract(&dir).unwrap(), extracted);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_plain_executable_has_none_and_a_damaged_one_is_refused() {
        let (dir, path) = file("plain", b"MZ just the window of the uninstaller");
        assert!(Package::open(&path).unwrap().is_none());
        std::fs::remove_dir_all(dir).unwrap();

        let mut bytes = vec![0u8; 8];
        bytes.extend(u64::MAX.to_le_bytes());
        bytes.extend(MAGIC);
        let (dir, path) = file("damaged", &bytes);
        assert!(Package::open(&path).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
