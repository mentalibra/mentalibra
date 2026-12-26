//! Which addresses this app calls.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use mentalibra_core::server_problem::ServerProblem;
use url::{Host, Url};

/// Decides about addresses that somebody typed, on this device or another
/// one. A link must not make this device call something at home.
#[derive(Debug)]
pub struct ServerAddressRules;

impl ServerAddressRules {
    /// The address to load, always encrypted. Names are not looked up here.
    pub fn check(address: &str) -> Result<Url, ServerProblem> {
        let address = address.trim();
        let address = match address.split_once("://") {
            // Calendars are often linked like this. It means nothing else.
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("webcal") => {
                format!("https://{rest}")
            }
            _ => address.to_owned(),
        };
        let url = Url::parse(&address).map_err(|_| ServerProblem::AddressNotAllowed)?;
        match url.scheme() {
            "https" => {}
            "http" => return Err(ServerProblem::NotSecure),
            _ => return Err(ServerProblem::AddressNotAllowed),
        }
        let is_allowed = match url.host() {
            Some(Host::Domain(name)) => !name.is_empty(),
            Some(Host::Ipv4(address)) => Self::is_public(address.into()),
            Some(Host::Ipv6(address)) => Self::is_public(address.into()),
            None => false,
        };
        if is_allowed {
            Ok(url)
        } else {
            Err(ServerProblem::AddressNotAllowed)
        }
    }

    /// Where the address leads, without anything secret.
    pub fn find_host(address: &str) -> Option<String> {
        Self::check(address).ok()?.host_str().map(ToOwned::to_owned)
    }

    /// Whether the address belongs to the public internet, not to this
    /// device, the network at home or something reserved.
    pub const fn is_public(address: IpAddr) -> bool {
        match address {
            IpAddr::V4(address) => is_public_v4(address),
            IpAddr::V6(address) => is_public_v6(address),
        }
    }
}

const fn is_public_v4(address: Ipv4Addr) -> bool {
    !matches!(
        address.octets(),
        [0 | 10 | 127 | 224.., ..]
            | [100, 64..128, ..]
            | [169, 254, ..]
            | [172, 16..32, ..]
            | [192, 0, 0 | 2, _]
            | [192, 88, 99, _]
            | [192, 168, ..]
            | [198, 18 | 19, ..]
            | [198, 51, 100, _]
            | [203, 0, 113, _]
    )
}

/// Only what is given out, without what stands for an IPv4 address.
const fn is_public_v6(address: Ipv6Addr) -> bool {
    match address.segments() {
        [0x2001, 0..0x200 | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..0x1000, ..] => false,
        [0x2000..0x4000, ..] => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calendar_link_is_always_loaded_encrypted() {
        for (typed, loaded) in [
            (
                "https://example.org/a.ics?key=1",
                "https://example.org/a.ics?key=1",
            ),
            (" webcal://example.org/a.ics\n", "https://example.org/a.ics"),
            ("WebCal://example.org:8443/a", "https://example.org:8443/a"),
            (
                "https://schule-köln.de/ä",
                "https://xn--schule-kln-lcb.de/%C3%A4",
            ),
            ("https://93.184.216.34/a", "https://93.184.216.34/a"),
            ("https://[2606:4700::1]/a", "https://[2606:4700::1]/a"),
        ] {
            let url = ServerAddressRules::check(typed).unwrap();
            assert_eq!(url.as_str(), loaded);
        }
        let plain = ServerAddressRules::check("http://example.org/a.ics");
        assert_eq!(plain, Err(ServerProblem::NotSecure));
    }

    #[test]
    fn nothing_but_the_internet_is_allowed() {
        for typed in [
            "",
            "example.org/a.ics",
            "file:///etc/passwd",
            "ftp://example.org/a",
            "https://",
            "webcal://",
            "https://127.0.0.1/a",
            "https://2130706433/a",
            "https://0x7f.1/a",
            "https://192.168.1.1/a",
            "webcal://192.168.1.1/a",
            "https://[::1]/a",
            "https://[fd00::1]/a",
            "https://[::ffff:192.168.1.1]/a",
        ] {
            assert_eq!(
                ServerAddressRules::check(typed),
                Err(ServerProblem::AddressNotAllowed),
                "{typed}"
            );
        }
    }

    #[test]
    fn only_the_host_of_an_address_is_shown() {
        let host = ServerAddressRules::find_host("webcal://key:word@example.org:8443/a?key=1");
        assert_eq!(host.as_deref(), Some("example.org"));
        assert_eq!(ServerAddressRules::find_host("http://example.org"), None);
    }

    #[test]
    fn the_edges_of_every_reserved_range_are_known() {
        for (address, expected) in [
            ("0.255.255.255", false),
            ("1.0.0.0", true),
            ("9.255.255.255", true),
            ("10.0.0.0", false),
            ("11.0.0.0", true),
            ("100.63.255.255", true),
            ("100.64.0.0", false),
            ("100.127.255.255", false),
            ("100.128.0.0", true),
            ("126.0.0.1", true),
            ("127.255.255.255", false),
            ("128.0.0.0", true),
            ("169.253.0.0", true),
            ("169.254.169.254", false),
            ("172.15.0.0", true),
            ("172.16.0.0", false),
            ("172.31.255.255", false),
            ("172.32.0.0", true),
            ("192.0.0.1", false),
            ("192.0.1.1", true),
            ("192.0.2.1", false),
            ("192.88.99.1", false),
            ("192.88.98.1", true),
            ("192.167.0.1", true),
            ("192.168.255.255", false),
            ("198.17.0.1", true),
            ("198.18.0.1", false),
            ("198.19.0.1", false),
            ("198.20.0.1", true),
            ("198.51.100.1", false),
            ("198.51.101.1", true),
            ("203.0.113.1", false),
            ("203.0.114.1", true),
            ("223.255.255.255", true),
            ("224.0.0.1", false),
            ("255.255.255.255", false),
            ("::", false),
            ("::1", false),
            ("::ffff:8.8.8.8", false),
            ("64:ff9b::808:808", false),
            ("1fff::1", false),
            ("2000::1", true),
            ("2001::1", false),
            ("2001:1ff::1", false),
            ("2001:200::1", true),
            ("2001:db7::1", true),
            ("2001:db8::1", false),
            ("2001:db9::1", true),
            ("2002::1", false),
            ("2003::1", true),
            ("3fff:fff::1", false),
            ("3fff:1000::1", true),
            ("4000::1", false),
            ("fc00::1", false),
            ("fe80::1", false),
            ("ff02::1", false),
        ] {
            let address = address.parse().unwrap();
            assert_eq!(
                ServerAddressRules::is_public(address),
                expected,
                "{address}"
            );
        }
    }
}
