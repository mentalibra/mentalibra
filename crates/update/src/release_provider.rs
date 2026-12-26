//! Fetches releases and packages from the page where the project publishes.

use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    time::Duration,
};

use ureq::Agent;

use crate::{
    package_digest::PackageDigest,
    release::{DownloadedPackage, Release, ReleaseChannel, ReleasePackage, SignedRelease},
    update::UpdateProblem,
};

/// Written by `scripts/release-file.mjs`.
const RELEASE_FILE: &str = "Mentalibra_update.json";

/// Whoever answers may be anybody until the signature is checked.
const LARGEST_RELEASE: u64 = 64 * 1024;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const RELEASE_TIMEOUT: Duration = Duration::from_mins(1);
/// Android stops work in the background after ten minutes.
const PACKAGE_TIMEOUT: Duration = Duration::from_mins(8);

/// Sends no more than the request itself: no version, nothing about the
/// device.
#[derive(Debug)]
pub struct ReleaseProvider {
    address: String,
    agent: Agent,
}

impl ReleaseProvider {
    /// `address` is the page with the releases, without a slash at the end.
    /// Once it is secure, everything it leads to has to be secure as well.
    pub fn new(address: &str) -> Self {
        Self {
            address: address.into(),
            agent: Agent::config_builder()
                .https_only(address.starts_with("https:"))
                .user_agent("Mentalibra")
                .timeout_connect(Some(CONNECT_TIMEOUT))
                .build()
                .into(),
        }
    }

    pub fn fetch_release(&self, channel: ReleaseChannel) -> Result<SignedRelease, UpdateProblem> {
        let folder = match channel {
            ReleaseChannel::Nightly => "download/nightly",
            ReleaseChannel::Stable => "latest/download",
        };
        let address = format!("{}/{folder}/{RELEASE_FILE}", self.address);
        let text = self
            .request(&address, RELEASE_TIMEOUT)
            .and_then(|mut body| body.with_config().limit(LARGEST_RELEASE).read_to_string())
            .map_err(|_| UpdateProblem::NotReachable)?;
        // Networks that ask for a login answer with a page of their own.
        serde_json::from_str(&text).map_err(|_| UpdateProblem::NotReachable)
    }

    /// Stops after the announced size. Nobody has checked yet what lies in
    /// `target` afterwards.
    pub fn download_package(
        &self,
        release: &Release,
        package: &ReleasePackage,
        target: &Path,
    ) -> Result<DownloadedPackage, UpdateProblem> {
        let tag = match release.channel {
            ReleaseChannel::Nightly => "nightly".to_owned(),
            ReleaseChannel::Stable => format!("v{}", release.version),
        };
        let address = format!("{}/download/{tag}/{}", self.address, package.file_name);
        let digest = self
            .save_package(&address, package.size, target)
            .map_err(|_| {
                let _ = fs::remove_file(target);
                UpdateProblem::NotReachable
            })?;
        Ok(digest.describe(target.to_owned()))
    }

    fn save_package(&self, address: &str, size: u64, target: &Path) -> io::Result<PackageDigest> {
        let body = self
            .request(address, PACKAGE_TIMEOUT)
            .map_err(io::Error::other)?;
        if let Some(folder) = target.parent() {
            fs::create_dir_all(folder)?;
        }
        let mut file = File::create(target)?;
        let content = Counted(body.into_reader(), PackageDigest::default());
        // One byte more shows that it is not what was announced.
        let mut content = content.take(size + 1);
        io::copy(&mut content, &mut file)?;
        file.sync_all()?;
        Ok(content.into_inner().1)
    }

    fn request(&self, address: &str, timeout: Duration) -> Result<ureq::Body, ureq::Error> {
        let request = self.agent.get(address).config();
        let request = request.timeout_global(Some(timeout)).build();
        Ok(request.call()?.into_body())
    }
}

/// Adds up everything that is read through it.
struct Counted<R>(R, PackageDigest);

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let size = self.0.read(buffer)?;
        self.1.write_all(&buffer[..size])?;
        Ok(size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_data::{NEW, TestServer, TestSigner, package_bytes, release};

    fn start() -> (TestServer, ReleaseProvider, tempfile::TempDir) {
        let server = TestServer::start();
        let releases = ReleaseProvider::new(&server.address);
        (server, releases, tempfile::tempdir().unwrap())
    }

    #[test]
    fn fetches_the_release_of_the_channel() {
        let (server, releases, _folder) = start();
        for (channel, path) in [
            (ReleaseChannel::Nightly, "/download/nightly"),
            (ReleaseChannel::Stable, "/latest/download"),
        ] {
            let signed = SignedRelease {
                content: path.into(),
                signature: "signature".into(),
            };
            let file = serde_json::to_vec(&signed).unwrap();
            server.put(&format!("{path}/Mentalibra_update.json"), file);
            assert_eq!(releases.fetch_release(channel), Ok(signed));
        }
    }

    #[test]
    fn a_page_that_is_no_release_does_not_count() {
        let (server, releases, _folder) = start();
        let failed = Err(UpdateProblem::NotReachable);
        assert_eq!(releases.fetch_release(ReleaseChannel::Nightly), failed);
        server.put("/download/nightly/Mentalibra_update.json", "<html>");
        assert_eq!(releases.fetch_release(ReleaseChannel::Nightly), failed);
    }

    #[test]
    fn does_not_read_an_endless_release() {
        let (server, releases, _folder) = start();
        let fetch = |size: usize| {
            let signed = SignedRelease {
                content: String::new(),
                signature: String::new(),
            };
            let mut file = serde_json::to_string(&signed).unwrap();
            file.push_str(&" ".repeat(size - file.len()));
            server.put("/download/nightly/Mentalibra_update.json", file);
            releases.fetch_release(ReleaseChannel::Nightly).is_ok()
        };
        assert!(fetch(64 * 1024 - 1));
        assert!(!fetch(64 * 1024 + 1));
    }

    #[test]
    fn refuses_to_leave_secure_connections() {
        let server = TestServer::start();
        // Nobody answers there, but it must not even try without encryption.
        let releases = ReleaseProvider::new("https://127.0.0.1:1");
        let failed = releases.agent.get(&server.address).call().unwrap_err();
        assert!(matches!(failed, ureq::Error::RequireHttpsOnly(_)));
        assert_eq!(server.requests(), Vec::<String>::new());
    }

    #[test]
    fn downloads_the_package_of_the_release() {
        let (server, releases, folder) = start();
        let nightly = release(NEW);
        let stable = Release {
            channel: ReleaseChannel::Stable,
            version: "1.2.3".into(),
            ..nightly.clone()
        };
        let package = &nightly.packages[1];
        let target = folder.path().join("new/update.apk");
        for (release, path) in [
            (&nightly, "/download/nightly/app.apk"),
            (&stable, "/download/v1.2.3/app.apk"),
        ] {
            server.clear();
            server.put(path, package_bytes(NEW));
            assert_eq!(
                releases.download_package(release, package, &target),
                Ok(DownloadedPackage {
                    path: target.clone(),
                    size: package.size,
                    sha256: package.sha256.clone(),
                })
            );
            assert_eq!(fs::read(&target).unwrap(), package_bytes(NEW));
        }
    }

    #[test]
    fn stops_after_the_announced_size() {
        let (server, releases, folder) = start();
        let release = release(NEW);
        let package = &release.packages[1];
        let target = folder.path().join("update.apk");
        server.put("/download/nightly/app.apk", vec![b'x'; 1_000_000]);
        let downloaded = releases
            .download_package(&release, package, &target)
            .unwrap();
        assert_eq!(downloaded.size, package.size + 1);
        assert_eq!(fs::metadata(&target).unwrap().len(), package.size + 1);
    }

    #[test]
    fn leaves_nothing_behind_if_it_fails() {
        let (server, releases, folder) = start();
        let release = release(NEW);
        let package = &release.packages[1];
        let target = folder.path().join("update.apk");
        let failed = Err(UpdateProblem::NotReachable);
        assert_eq!(
            releases.download_package(&release, package, &target),
            failed
        );
        server.publish(&TestSigner::new(1), &release);
        fs::create_dir(&target).unwrap();
        assert_eq!(
            releases.download_package(&release, package, &target),
            failed
        );
        assert!(!folder.path().join("cut.apk").exists());
        // The announced size never arrives.
        server.cut_off("/download/nightly/app.apk");
        assert_eq!(
            releases.download_package(&release, package, &folder.path().join("cut.apk")),
            failed
        );
        assert!(!folder.path().join("cut.apk").exists());
    }
}
