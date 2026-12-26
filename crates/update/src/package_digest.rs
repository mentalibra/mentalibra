//! Adds up what a package consists of, while it is read.

use std::{
    fmt::Write as _,
    io::{self, Write},
    path::PathBuf,
};

use sha2::{Digest, Sha256};

use crate::release::DownloadedPackage;

/// Everything that is written to it counts.
#[derive(Debug, Default)]
pub struct PackageDigest {
    sha256: Sha256,
    size: u64,
}

impl PackageDigest {
    pub fn describe(self, path: PathBuf) -> DownloadedPackage {
        let mut sha256 = String::new();
        for byte in self.sha256.finalize() {
            let _ = write!(sha256, "{byte:02x}");
        }
        DownloadedPackage {
            path,
            size: self.size,
            sha256,
        }
    }
}

impl Write for PackageDigest {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.sha256.update(bytes);
        self.size += bytes.len() as u64;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_up_all_parts() {
        let mut digest = PackageDigest::default();
        for part in ["a", "bc"] {
            digest.write_all(part.as_bytes()).unwrap();
        }
        assert_eq!(
            digest.describe("update.apk".into()),
            DownloadedPackage {
                path: "update.apk".into(),
                size: 3,
                // The digest of "abc" in FIPS 180-2.
                sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
            }
        );
    }
}
