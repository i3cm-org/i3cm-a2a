//! Where a request comes from, and how often one source may try to redeem a code. No input or
//! output here; the count is the only thing the gateway remembers from one request to the next.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Attempts to redeem a code one source has in [`WINDOW`].
pub const ATTEMPTS: usize = 5;
pub const WINDOW: Duration = Duration::from_secs(60);
/// Sources counted at the same time, so that the count cannot fill the memory. When as many have
/// tried within [`WINDOW`], further ones are refused until there is room again.
const MAX_SOURCES: usize = 10_000;

/// The proxies whose `X-Forwarded-For` is believed: addresses and CIDR ranges.
#[derive(Debug, Default)]
pub struct Proxies(Vec<(IpAddr, u32)>);

impl Proxies {
    /// Reads a comma-separated list; an entry that is neither an address nor a range is an error.
    pub fn parse(list: &str) -> Result<Self, String> {
        list.split(',')
            .map(str::trim)
            .filter(|e| !e.is_empty())
            .map(|entry| {
                let bad = || format!("`{entry}` is no address and no CIDR range");
                let (net, bits) = entry
                    .split_once('/')
                    .map_or((entry, None), |(n, b)| (n, Some(b)));
                let net: IpAddr = net.parse().map_err(|_| bad())?;
                let widest = if net.is_ipv4() { 32 } else { 128 };
                let bits = match bits {
                    None => widest,
                    Some(b) => b.parse().ok().filter(|b| *b <= widest).ok_or_else(bad)?,
                };
                // an IPv4 address written as IPv6 is the IPv4 address, as everywhere here
                Ok(match net.to_canonical() {
                    IpAddr::V4(v4) if net.is_ipv6() && bits >= 96 => (v4.into(), bits - 96),
                    _ => (net, bits),
                })
            })
            .collect::<Result<_, _>>()
            .map(Proxies)
    }

    fn contain(&self, addr: IpAddr) -> bool {
        self.0.iter().any(|(net, bits)| match (net, addr) {
            (IpAddr::V4(n), IpAddr::V4(a)) => {
                let host = u32::MAX.checked_shr(*bits).unwrap_or(0);
                n.to_bits() | host == a.to_bits() | host
            }
            (IpAddr::V6(n), IpAddr::V6(a)) => {
                let host = u128::MAX.checked_shr(*bits).unwrap_or(0);
                n.to_bits() | host == a.to_bits() | host
            }
            _ => false,
        })
    }
}

/// The address a request comes from: the peer of the connection or, if that is a trusted proxy,
/// the last address in `X-Forwarded-For` that is none. What stands before it the client may have
/// written itself.
pub fn address(peer: IpAddr, forwarded: &[&str], trusted: &Proxies) -> IpAddr {
    let mut at = peer.to_canonical();
    let mut hops = forwarded.iter().rev().flat_map(|v| v.rsplit(','));
    while trusted.contain(at) {
        let Some(hop) = hops.next().and_then(|e| hop(e.trim())) else {
            break;
        };
        at = hop;
    }
    at
}

/// An entry of `X-Forwarded-For`: an address, by some proxies with a port, an IPv6 address by some
/// in brackets.
fn hop(entry: &str) -> Option<IpAddr> {
    let bare = entry
        .strip_prefix('[')
        .and_then(|e| e.strip_suffix(']'))
        .filter(|e| e.contains(':'))
        .unwrap_or(entry);
    let addr = bare
        .parse::<IpAddr>()
        .or_else(|_| entry.parse::<SocketAddr>().map(|s| s.ip()));
    addr.ok().map(|a| a.to_canonical())
}

/// What attempts are counted for: an IPv4 address, or the /64 network of an IPv6 address, because
/// whoever has one address there usually has all of them.
fn counted(from: IpAddr) -> IpAddr {
    match from.to_canonical() {
        IpAddr::V6(a) => IpAddr::V6((a.to_bits() >> 64 << 64).into()),
        v4 => v4,
    }
}

/// The attempts of the last minute per source, in the memory of this process.
#[derive(Default)]
pub struct Attempts(Mutex<HashMap<IpAddr, Vec<Instant>>>);

impl Attempts {
    /// Counts an attempt; false if the source has used up its attempts or there is no room to count
    /// it (this one is not counted).
    pub fn allow(&self, from: IpAddr, now: Instant) -> bool {
        let from = counted(from);
        let recent = |t: &Instant| now.saturating_duration_since(*t) < WINDOW;
        let mut per = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if per.len() >= MAX_SOURCES && !per.contains_key(&from) {
            per.retain(|_, times| times.iter().any(recent));
            if per.len() >= MAX_SOURCES {
                return false;
            }
        }
        let times = per.entry(from).or_default();
        times.retain(recent);
        if times.len() >= ATTEMPTS {
            return false;
        }
        times.push(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }

    #[test]
    fn proxies_are_addresses_and_ranges() {
        let p = Proxies::parse("10.0.0.1, 192.168.4.0/22,fd00::/8").unwrap();
        for inside in ["10.0.0.1", "192.168.7.255", "fd12::1"] {
            assert!(p.contain(ip(inside)), "{inside}");
        }
        for outside in ["10.0.0.2", "192.168.8.0", "fe80::1"] {
            assert!(!p.contain(ip(outside)), "{outside}");
        }
        assert!(
            Proxies::parse("0.0.0.0/0")
                .unwrap()
                .contain(ip("203.0.113.8"))
        );
        assert!(!Proxies::parse("").unwrap().contain(ip("127.0.0.1")));
        // IPv4 written as IPv6 means the same proxies
        for (mapped, inside, outside) in [
            ("::ffff:10.0.0.1", "10.0.0.1", "10.0.0.2"),
            ("::ffff:10.0.0.0/120", "10.0.0.255", "10.0.1.0"),
        ] {
            let p = Proxies::parse(mapped).unwrap();
            assert!(p.contain(ip(inside)) && !p.contain(ip(outside)), "{mapped}");
            assert_eq!(address(ip(inside), &["203.0.113.9"], &p), ip("203.0.113.9"));
        }
        for bad in ["proxy.example.org", "10.0.0.0/33", "10.0.0.0/x"] {
            assert!(Proxies::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_a_trusted_proxy_names_the_source() {
        let p = Proxies::parse("10.0.0.0/24").unwrap();
        // from anybody else the header counts for nothing
        assert_eq!(
            address(ip("192.0.2.4"), &["203.0.113.9"], &p),
            ip("192.0.2.4")
        );
        assert_eq!(
            address(ip("10.0.0.1"), &["203.0.113.9"], &p),
            ip("203.0.113.9")
        );
        // what the client wrote itself stands before what the proxy added
        assert_eq!(
            address(ip("10.0.0.1"), &["198.51.100.6, 203.0.113.9"], &p),
            ip("203.0.113.9")
        );
        assert_eq!(
            address(
                ip("10.0.0.1"),
                &["198.51.100.6", "203.0.113.9, 10.0.0.2"],
                &p
            ),
            ip("203.0.113.9")
        );
        assert_eq!(
            address(ip("10.0.0.1"), &["203.0.113.9:4711"], &p),
            ip("203.0.113.9")
        );
        for (written, meant) in [
            ("2001:db8::9", "2001:db8::9"),
            ("[2001:db8::9]", "2001:db8::9"),
            ("[2001:db8::9]:4711", "2001:db8::9"),
            // no address: the proxy itself is all that is known
            ("[2001:db8::9", "10.0.0.1"),
            ("[203.0.113.9]", "10.0.0.1"),
            ("unknown", "10.0.0.1"),
        ] {
            assert_eq!(address(ip("10.0.0.1"), &[written], &p), ip(meant));
        }
        assert_eq!(address(ip("10.0.0.1"), &[], &p), ip("10.0.0.1"));
        // an IPv4 address on an IPv6 socket is the IPv4 address
        assert_eq!(
            address(ip("::ffff:10.0.0.1"), &["::ffff:203.0.113.9"], &p),
            ip("203.0.113.9")
        );
    }

    #[test]
    fn five_attempts_a_minute_per_source() {
        let a = Attempts::default();
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        for i in 0..5 {
            assert!(a.allow(ip("192.0.2.1"), at(i)), "attempt {i}");
        }
        assert!(!a.allow(ip("192.0.2.1"), at(5)));
        assert!(a.allow(ip("192.0.2.2"), at(5)));
        assert!(!a.allow(ip("192.0.2.1"), at(59)));
        assert!(a.allow(ip("192.0.2.1"), at(60)));
        assert!(!a.allow(ip("192.0.2.1"), at(60)));
    }

    #[test]
    fn an_ipv6_network_is_one_source() {
        let a = Attempts::default();
        let now = Instant::now();
        for i in 1..=5 {
            assert!(a.allow(ip(&format!("2001:db8:0:1:{i}::{i}")), now));
        }
        assert!(!a.allow(ip("2001:db8:0:1:ffff::9"), now));
        assert!(a.allow(ip("2001:db8:0:2::1"), now));
        // IPv4 addresses written as IPv6 stay apart, and are the same as the plain ones
        for _ in 0..5 {
            assert!(a.allow(ip("::ffff:192.0.2.1"), now));
        }
        assert!(!a.allow(ip("192.0.2.1"), now));
        assert!(a.allow(ip("::ffff:192.0.2.2"), now));
    }

    #[test]
    fn the_count_stays_small() {
        let a = Attempts::default();
        let start = Instant::now();
        for i in 0..MAX_SOURCES {
            assert!(a.allow(ip(&format!("2001:db8:0:{i:x}::1")), start));
        }
        assert!(!a.allow(ip("203.0.113.1"), start), "no room to count");
        assert_eq!(a.0.lock().unwrap().len(), MAX_SOURCES);
        // a source counted already goes on, and expired ones make room
        assert!(a.allow(ip("2001:db8:0:1::1"), start));
        assert!(a.allow(ip("203.0.113.1"), start + WINDOW));
        assert_eq!(a.0.lock().unwrap().len(), 1);
    }
}
