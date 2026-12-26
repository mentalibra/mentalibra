//! Calls servers on the internet, and nothing at home.

use std::{fmt, net::IpAddr, time::Duration};

use ureq::{
    Agent, Error,
    config::Config,
    http::Uri,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{DefaultConnector, NextTimeout},
    },
};

/// Tells nothing about the household or the device.
pub(crate) fn create_agent(
    is_https_only: bool,
    may_call: fn(IpAddr) -> bool,
    timeout: Duration,
    max_redirects: u32,
) -> Agent {
    let config = Config::builder()
        .https_only(is_https_only)
        .http_status_as_error(false)
        .max_redirects(max_redirects)
        .timeout_global(Some(timeout))
        // A proxy would look the name up on its own.
        .proxy(None)
        .user_agent("Mentalibra")
        .build();
    let resolver = CheckingResolver {
        inner: DefaultResolver::default(),
        may_call,
    };
    Agent::with_parts(config, DefaultConnector::default(), resolver)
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
pub(crate) struct NotPublic;

impl fmt::Display for NotPublic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("not a public address")
    }
}

impl std::error::Error for NotPublic {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reason_is_named() {
        let error = Error::Other(Box::new(NotPublic));
        assert!(error.to_string().contains("not a public address"));
    }
}
