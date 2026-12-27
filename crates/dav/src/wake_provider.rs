//! Wakes phones through the push service they have chosen (ADR 0012).

use std::{fmt, net::IpAddr, time::Duration};

use ureq::Agent;
use url::Url;

use crate::{server_address_rules::ServerAddressRules, web_agent::create_agent};

const TIMEOUT: Duration = Duration::from_secs(15);

/// A phone that was off for a day syncs anyway.
const SECONDS_TO_KEEP: &str = "86400";

/// Sends wake signals. A signal only says "have a look".
pub trait WakeProvider: fmt::Debug + Send + Sync {
    /// Returns whether the push service has taken it.
    fn send(&self, url: &Url) -> bool;
}

/// Sends over HTTPS, and only to the public internet.
#[derive(Debug)]
pub struct HttpsWakeProvider {
    agent: Agent,
}

impl Default for HttpsWakeProvider {
    fn default() -> Self {
        Self::new(true, ServerAddressRules::is_public)
    }
}

impl HttpsWakeProvider {
    fn new(is_https_only: bool, may_call: fn(IpAddr) -> bool) -> Self {
        Self {
            // Nobody has a reason to send a signal somewhere else.
            agent: create_agent(is_https_only, may_call, TIMEOUT, 0),
        }
    }
}

impl WakeProvider for HttpsWakeProvider {
    fn send(&self, url: &Url) -> bool {
        let request = self.agent.post(url.as_str());
        let response = request.header("TTL", SECONDS_TO_KEEP).send_empty();
        response.is_ok_and(|response| response.status().is_success())
    }
}

/// Signals that only a test sees.
#[cfg(any(test, feature = "test-data"))]
pub mod test_data {
    use std::sync::{Mutex, PoisonError};

    use super::*;

    #[derive(Debug, Default)]
    pub struct MemorySignals {
        state: Mutex<State>,
    }

    #[derive(Debug, Default)]
    struct State {
        sent: Vec<String>,
        is_offline: bool,
    }

    impl MemorySignals {
        /// The addresses since somebody last asked.
        pub fn take(&self) -> Vec<String> {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::take(&mut state.sent)
        }

        pub fn set_offline(&self, is_offline: bool) {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.is_offline = is_offline;
        }
    }

    impl WakeProvider for MemorySignals {
        fn send(&self, url: &Url) -> bool {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !state.is_offline {
                state.sent.push(url.to_string());
            }
            !state.is_offline
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
        time::Duration,
    };

    use super::*;

    /// Answers one request with this status and returns what it was.
    fn send(status: &'static str) -> (bool, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (sender, requests) = mpsc::channel();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = Vec::new();
            let mut part = [0; 1024];
            while !request.windows(4).any(|end| end == b"\r\n\r\n") {
                let length = stream.read(&mut part).unwrap();
                request.extend_from_slice(&part[..length]);
            }
            let answer = format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\n\r\n");
            stream.write_all(answer.as_bytes()).unwrap();
            sender.send(String::from_utf8(request).unwrap()).unwrap();
        });
        let url = Url::parse(&format!("http://127.0.0.1:{port}/topic?up=1")).unwrap();
        let provider = HttpsWakeProvider::new(false, |_| true);
        let is_taken = provider.send(&url);
        let request = requests.recv_timeout(Duration::from_secs(5));
        (is_taken, request.unwrap())
    }

    #[test]
    fn a_signal_tells_nothing() {
        let (is_taken, request) = send("200 OK");
        assert!(is_taken);
        let mut lines = request.lines();
        assert_eq!(lines.next(), Some("POST /topic?up=1 HTTP/1.1"));
        let mut names: Vec<_> = lines
            .take_while(|line| !line.is_empty())
            .filter_map(|line| Some(line.split_once(':')?.0.to_lowercase()))
            .collect();
        names.sort();
        let known = [
            "accept",
            "accept-encoding",
            "content-length",
            "host",
            "ttl",
            "user-agent",
        ];
        assert!(
            names.iter().all(|name| known.contains(&name.as_str())),
            "{names:?}"
        );
        assert!(request.to_lowercase().contains("ttl: 86400"));
        assert!(
            request
                .to_lowercase()
                .contains("user-agent: mentalibra\r\n")
        );
        assert!(request.ends_with("\r\n\r\n"), "no content");
    }

    #[test]
    fn only_a_signal_that_was_taken_counts() {
        assert!(send("202 Accepted").0);
        for status in ["404 Not Found", "302 Found", "500 Internal Server Error"] {
            assert!(!send(status).0, "{status}");
        }
    }

    #[test]
    fn nothing_at_home_is_ever_called() {
        let provider = HttpsWakeProvider::default();
        for url in [
            "https://localhost/",
            "https://127.0.0.1/",
            "http://example.org/",
        ] {
            assert!(!provider.send(&Url::parse(url).unwrap()), "{url}");
        }
        assert!(!format!("{provider:?}").is_empty());
    }
}
