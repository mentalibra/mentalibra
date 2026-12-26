//! Loads files from the internet.

use std::{fmt, io::Read, net::IpAddr, time::Duration};

use mentalibra_core::server_problem::ServerProblem;
use ureq::{
    Agent, Error,
    config::Config,
    http::Uri,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};
use url::Url;

use crate::server_address_rules::ServerAddressRules;

/// Much more than any calendar. An old phone must not run out of memory.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const TIMEOUT: Duration = Duration::from_secs(30);
const MAX_REDIRECTS: u32 = 5;

/// The files of the internet, without any account.
pub trait WebFileProvider: fmt::Debug + Send + Sync {
    fn load(&self, url: &Url) -> Result<Vec<u8>, ServerProblem>;
}

/// Loads over HTTPS, and only from the public internet.
#[derive(Debug)]
pub struct HttpsFileProvider {
    agent: Agent,
}

impl Default for HttpsFileProvider {
    fn default() -> Self {
        Self::new(true, ServerAddressRules::is_public)
    }
}

impl HttpsFileProvider {
    fn new(is_https_only: bool, may_call: fn(IpAddr) -> bool) -> Self {
        let config = Config::builder()
            .https_only(is_https_only)
            .http_status_as_error(false)
            .max_redirects(MAX_REDIRECTS)
            .timeout_global(Some(TIMEOUT))
            // A proxy would look the name up on its own.
            .proxy(None)
            .user_agent("Mentalibra")
            .build();
        let resolver = CheckingResolver {
            inner: DefaultResolver::default(),
            may_call,
        };
        Self {
            agent: Agent::with_parts(config, DefaultConnector::default(), resolver),
        }
    }
}

impl WebFileProvider for HttpsFileProvider {
    fn load(&self, url: &Url) -> Result<Vec<u8>, ServerProblem> {
        // The errors may hold the address, which is secret.
        let response = self.agent.get(url.as_str()).call();
        let response = response.map_err(|error| convert(&error))?;
        let status = response.status().as_u16();
        if status != 200 {
            return Err(ServerProblem::Refused(status));
        }
        let mut file = Vec::new();
        let body = response.into_body().into_reader();
        // Counted after unpacking.
        body.take(MAX_BYTES + 1)
            .read_to_end(&mut file)
            .map_err(|_| ServerProblem::NotReachable)?;
        if file.len() as u64 > MAX_BYTES {
            return Err(ServerProblem::TooLarge);
        }
        Ok(file)
    }
}

fn convert(error: &Error) -> ServerProblem {
    match error {
        Error::RequireHttpsOnly(_) | Error::Tls(_) | Error::Rustls(_) => ServerProblem::NotSecure,
        Error::Other(error) if error.is::<NotPublic>() => ServerProblem::AddressNotAllowed,
        _ => ServerProblem::NotReachable,
    }
}

/// Looks names up and passes on only what may be called. The connection goes
/// to the very address that was checked: a second look could give another one.
/// Asked again for every redirect.
#[derive(Debug)]
struct CheckingResolver {
    inner: DefaultResolver,
    may_call: fn(IpAddr) -> bool,
}

impl Resolver for CheckingResolver {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let found = self.inner.resolve(uri, config, timeout)?;
        let mut allowed = self.empty();
        let may_call = |address: &&std::net::SocketAddr| (self.may_call)(address.ip());
        for address in found.iter().filter(may_call) {
            allowed.push(*address);
        }
        if allowed.is_empty() {
            return Err(Error::Other(Box::new(NotPublic)));
        }
        Ok(allowed)
    }
}

/// The name leads into a network that is not public.
#[derive(Debug)]
struct NotPublic;

impl fmt::Display for NotPublic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a public address")
    }
}

impl std::error::Error for NotPublic {}

/// Files that a test puts there.
#[cfg(any(test, feature = "test-data"))]
pub mod test_data {
    use std::{
        collections::BTreeMap,
        sync::{Mutex, PoisonError},
    };

    use super::*;

    #[derive(Debug, Default)]
    pub struct MemoryFiles {
        files: Mutex<BTreeMap<String, Result<Vec<u8>, ServerProblem>>>,
    }

    impl MemoryFiles {
        pub fn put(&self, url: &str, file: Result<&str, ServerProblem>) {
            let mut files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
            files.insert(url.to_owned(), file.map(|text| text.as_bytes().to_vec()));
        }
    }

    impl WebFileProvider for MemoryFiles {
        fn load(&self, url: &Url) -> Result<Vec<u8>, ServerProblem> {
            let files = self.files.lock().unwrap_or_else(PoisonError::into_inner);
            let file = files.get(url.as_str()).cloned();
            file.unwrap_or(Err(ServerProblem::NotReachable))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
        thread,
    };

    use super::*;

    /// Answers every request with what `answer` makes of its path.
    fn serve(answer: fn(&str, u16) -> Vec<u8>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
                let Some(Ok(request)) = lines.next() else {
                    continue;
                };
                while lines
                    .next()
                    .is_some_and(|line| line.is_ok_and(|line| !line.is_empty()))
                {}
                let path = request.split(' ').nth(1).unwrap().to_owned();
                // The app may hang up in the middle.
                let _ = stream.write_all(&answer(&path, port));
            }
        });
        port
    }

    fn respond(status: &str, body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        [head.as_bytes(), body].concat()
    }

    fn redirect(target: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        )
        .into_bytes()
    }

    /// Like the real one, but it may call the test server without encryption.
    fn open_provider() -> HttpsFileProvider {
        HttpsFileProvider::new(false, |address| address == IpAddr::from([127, 0, 0, 1]))
    }

    fn load(provider: &HttpsFileProvider, url: &str) -> Result<Vec<u8>, ServerProblem> {
        provider.load(&Url::parse(url).unwrap())
    }

    #[test]
    fn loads_a_file_and_follows_redirects_but_not_forever() {
        let port = serve(|path, port| match path {
            "/file?key=1" => respond("200 OK", b"content"),
            "/moved" => redirect(&format!("http://127.0.0.1:{port}/file?key=1")),
            "/circle" => redirect("/circle"),
            "/secret" => respond("403 Forbidden", b""),
            _ => respond("404 Not Found", b""),
        });
        let load = |path| load(&open_provider(), &format!("http://127.0.0.1:{port}{path}"));
        assert_eq!(load("/file?key=1"), Ok(b"content".to_vec()));
        assert_eq!(load("/moved"), Ok(b"content".to_vec()));
        assert_eq!(load("/circle"), Err(ServerProblem::NotReachable));
        assert_eq!(load("/secret"), Err(ServerProblem::Refused(403)));
        assert_eq!(load("/other"), Err(ServerProblem::Refused(404)));
    }

    #[test]
    fn only_what_the_check_refused_is_not_allowed() {
        let problem = |error| convert(&Error::Other(error));
        let refused = problem(Box::new(NotPublic));
        assert_eq!(refused, ServerProblem::AddressNotAllowed);
        assert_eq!(
            problem("something else".into()),
            ServerProblem::NotReachable
        );
    }

    #[test]
    fn stops_at_twenty_megabytes() {
        const LIMIT: usize = 20 * 1024 * 1024;
        let port = serve(|path, _| {
            let size = path[1..].parse().unwrap();
            respond("200 OK", &vec![b' '; size])
        });
        let load = |size| load(&open_provider(), &format!("http://127.0.0.1:{port}/{size}"));
        assert_eq!(load(LIMIT).map(|file| file.len()), Ok(LIMIT));
        assert_eq!(load(LIMIT + 1), Err(ServerProblem::TooLarge));
    }

    #[test]
    fn a_file_that_breaks_off_is_no_file() {
        let port = serve(|_, _| b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\n\r\nhalf".to_vec());
        let loaded = load(&open_provider(), &format!("http://127.0.0.1:{port}/"));
        assert_eq!(loaded, Err(ServerProblem::NotReachable));
    }

    /// The names are harmless, where they lead is not.
    #[test]
    fn never_calls_anything_at_home() {
        let is_public = ServerAddressRules::is_public;
        let real = HttpsFileProvider::new(false, is_public);
        let port = serve(|_, _| respond("200 OK", b"router"));
        for host in ["localhost", "127.0.0.1", "[::1]", "0.0.0.0"] {
            let loaded = load(&real, &format!("http://{host}:{port}/"));
            assert_eq!(loaded, Err(ServerProblem::AddressNotAllowed), "{host}");
        }
        let port = serve(|_, _| redirect("http://127.0.0.2/"));
        let loaded = load(&open_provider(), &format!("http://127.0.0.1:{port}/"));
        assert_eq!(loaded, Err(ServerProblem::AddressNotAllowed));
    }

    #[test]
    fn never_loads_without_encryption() {
        let real = HttpsFileProvider::default();
        let loaded = load(&real, "http://example.org/");
        assert_eq!(loaded, Err(ServerProblem::NotSecure));
        let home = load(&real, "https://localhost/");
        assert_eq!(home, Err(ServerProblem::AddressNotAllowed));
        assert!(!format!("{real:?}").is_empty());
    }
}
