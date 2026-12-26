//! Stand-ins and invented releases for tests.

use std::{
    collections::HashMap,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    thread,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use blake2::{Blake2b512, Digest};
use ed25519_dalek::{Signer, SigningKey};
use mentalibra_core::{
    household::Timestamp,
    reminder::{NotificationAccess, NotificationContent},
};
use mentalibra_household::notification_provider::NotificationProvider;
use sha2::Sha256;

use crate::{
    app_build_provider::AppBuildProvider,
    connection_provider::ConnectionProvider,
    installer_provider::InstallerProvider,
    release::{AppBuild, Platform, Release, ReleaseChannel, ReleasePackage, SignedRelease},
    update::{Connection, InstallAccess, InstallOutcome, USUAL_PREFERENCES, UpdateRecord},
};

pub const OLD: &str = "0.1.0-nightly.20261225.41";
pub const RUNNING: &str = "0.1.0-nightly.20261226.42";
pub const NEW: &str = "0.1.0-nightly.20261227.43";
pub const NEWER: &str = "0.1.0-nightly.20261228.44";
pub const HOUR: i64 = 60 * 60 * 1000;
pub const DAY: i64 = 24 * HOUR;

pub fn at(unix_millis: i64) -> Timestamp {
    Timestamp { unix_millis }
}

pub fn running_build() -> AppBuild {
    AppBuild {
        version: RUNNING.into(),
        channel: Some(ReleaseChannel::Nightly),
        platform: Platform::Android,
    }
}

/// The package that goes with [`release`].
pub fn package_bytes(version: &str) -> Vec<u8> {
    format!("package of {version}").into_bytes()
}

pub fn release(version: &str) -> Release {
    let bytes = package_bytes(version);
    let package = |platform, file_name: &str| ReleasePackage {
        platform,
        file_name: file_name.into(),
        size: bytes.len() as u64,
        sha256: hex(&Sha256::digest(&bytes)),
    };
    Release {
        version: version.into(),
        channel: ReleaseChannel::Nightly,
        packages: vec![
            package(Platform::Windows, "app.exe"),
            package(Platform::Android, "app.apk"),
        ],
    }
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Nothing found, nothing checked yet.
pub fn fresh_record() -> UpdateRecord {
    UpdateRecord {
        preferences: USUAL_PREFERENCES,
        last_check_at: None,
        last_success_at: None,
        newest: None,
        signed: None,
        is_ready: false,
        announced_version: None,
        attempted_version: None,
        is_unattended: false,
        is_installing: false,
        problem: None,
    }
}

/// Signs like `tauri signer sign`.
pub struct TestSigner(SigningKey);

const KEY_ID: &[u8; 8] = b"testtest";

impl TestSigner {
    pub fn new(seed: u8) -> Self {
        Self(SigningKey::from_bytes(&[seed; 32]))
    }

    pub fn public_key(&self) -> String {
        let key = [&b"Ed"[..], KEY_ID, self.0.verifying_key().as_bytes()].concat();
        STANDARD.encode(format!(
            "untrusted comment: key\n{}\n",
            STANDARD.encode(key)
        ))
    }

    pub fn sign(&self, content: &[u8]) -> String {
        self.sign_as(b"ED", &Blake2b512::digest(content))
    }

    /// The older kind of signature, without a digest.
    pub fn sign_like_before(&self, content: &[u8]) -> String {
        self.sign_as(b"Ed", content)
    }

    fn sign_as(&self, kind: &[u8; 2], message: &[u8]) -> String {
        let signature = self.0.sign(message).to_bytes();
        let comment = "timestamp:1\tfile:release.json";
        let global = [&signature[..], comment.as_bytes()].concat();
        let global = self.0.sign(&global).to_bytes();
        STANDARD.encode(format!(
            "untrusted comment: signature\n{}\ntrusted comment: {comment}\n{}\n",
            STANDARD.encode([&kind[..], KEY_ID, &signature].concat()),
            STANDARD.encode(global),
        ))
    }

    pub fn sign_release(&self, release: &Release) -> SignedRelease {
        let content = serde_json::to_string(release).unwrap();
        let signature = self.sign(content.as_bytes());
        SignedRelease { content, signature }
    }
}

type Files = Arc<Mutex<HashMap<String, Vec<u8>>>>;

/// Answers like GitHub, but only on this computer.
#[derive(Clone)]
pub struct TestServer {
    pub address: String,
    files: Files,
    /// Answers that announce more than comes.
    cut_off: Arc<Mutex<Vec<String>>>,
    requests: Arc<Mutex<Vec<String>>>,
}

impl TestServer {
    pub fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = Self {
            address: format!("http://{}", listener.local_addr().unwrap()),
            files: Files::default(),
            cut_off: Arc::default(),
            requests: Arc::default(),
        };
        let answering = server.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                let _ = reader.read_line(&mut line);
                let mut header = String::new();
                while reader.read_line(&mut header).is_ok_and(|read| read > 2) {
                    header.clear();
                }
                let path = line.split(' ').nth(1).unwrap_or_default().to_owned();
                let file = answering.files.lock().unwrap().get(&path).cloned();
                let is_cut_off = answering.cut_off.lock().unwrap().contains(&path);
                answering.requests.lock().unwrap().push(path);
                let (status, body) = match file {
                    Some(body) => ("200 OK", body),
                    None => ("404 Not Found", b"not found".to_vec()),
                };
                let length = body.len() + usize::from(is_cut_off);
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
                );
                let _ = stream.write_all(head.as_bytes());
                let _ = stream.write_all(&body);
            }
        });
        server
    }

    pub fn put(&self, path: &str, content: impl Into<Vec<u8>>) {
        let mut files = self.files.lock().unwrap();
        files.insert(path.into(), content.into());
    }

    pub fn cut_off(&self, path: &str) {
        self.cut_off.lock().unwrap().push(path.into());
    }

    pub fn clear(&self) {
        self.files.lock().unwrap().clear();
    }

    /// Everything a nightly consists of.
    pub fn publish(&self, signer: &TestSigner, release: &Release) {
        let signed = signer.sign_release(release);
        let file = serde_json::to_vec(&signed).unwrap();
        self.put("/download/nightly/Mentalibra_update.json", file);
        for package in &release.packages {
            self.put(
                &format!("/download/nightly/{}", package.file_name),
                package_bytes(&release.version),
            );
        }
    }

    pub fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
}

#[derive(Debug)]
pub struct TestBuild(pub AppBuild);

impl AppBuildProvider for TestBuild {
    fn read_build(&self) -> AppBuild {
        self.0.clone()
    }
}

/// The device that everything runs on.
#[derive(Debug)]
pub struct TestDevice {
    pub connection: Mutex<Connection>,
    pub access: Mutex<InstallAccess>,
    pub outcome: Mutex<InstallOutcome>,
    pub installed: Mutex<Vec<(PathBuf, Vec<u8>, bool)>>,
    pub shown: Mutex<Vec<NotificationContent>>,
    pub may_show: Mutex<bool>,
}

impl Default for TestDevice {
    fn default() -> Self {
        Self {
            connection: Mutex::new(Connection::Unmetered),
            access: Mutex::new(InstallAccess::Silent),
            outcome: Mutex::new(InstallOutcome::Installing),
            installed: Mutex::default(),
            shown: Mutex::default(),
            may_show: Mutex::new(true),
        }
    }
}

impl ConnectionProvider for TestDevice {
    fn read_connection(&self) -> Connection {
        *self.connection.lock().unwrap()
    }
}

impl InstallerProvider for TestDevice {
    fn read_access(&self) -> InstallAccess {
        *self.access.lock().unwrap()
    }

    fn install(&self, package: &Path, may_ask: bool) -> InstallOutcome {
        let bytes = std::fs::read(package).unwrap();
        let mut installed = self.installed.lock().unwrap();
        installed.push((package.to_owned(), bytes, may_ask));
        *self.outcome.lock().unwrap()
    }
}

impl NotificationProvider for TestDevice {
    fn read_access(&self) -> NotificationAccess {
        NotificationAccess::Allowed
    }

    fn request_access(&self) -> NotificationAccess {
        NotificationAccess::Allowed
    }

    fn show(&self, content: &NotificationContent) -> bool {
        self.shown.lock().unwrap().push(content.clone());
        *self.may_show.lock().unwrap()
    }

    fn hide_all(&self) {}

    fn read_language(&self) -> String {
        "de-DE".into()
    }
}
