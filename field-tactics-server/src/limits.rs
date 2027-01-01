//! How often one client address may use the replay links.

use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::http::HeaderMap;

/// Replay links one address may turn on or off, and shared replays it may
/// open, per [`WINDOW`].
pub const MAX_SHARES: usize = 120;
pub const MAX_SHARED_VIEWS: usize = 300;
pub const WINDOW: Duration = Duration::from_secs(600);

/// Counts requests per address over a sliding window.
#[derive(Debug)]
pub struct Limiter {
    limit: usize,
    hits: Mutex<HashMap<IpAddr, VecDeque<Instant>>>,
}

impl Limiter {
    pub fn new(limit: usize) -> Limiter {
        Limiter {
            limit,
            hits: Mutex::new(HashMap::new()),
        }
    }

    /// Counts a request; false once the address is over its limit.
    pub fn allow(&self, address: IpAddr) -> bool {
        self.allow_at(address, Instant::now())
    }

    fn allow_at(&self, address: IpAddr, now: Instant) -> bool {
        let mut hits = self.hits.lock().unwrap_or_else(PoisonError::into_inner);
        let old = |t: &Instant| now.saturating_duration_since(*t) >= WINDOW;
        hits.retain(|_, times| times.back().is_some_and(|t| !old(t)));
        let times = hits.entry(address).or_default();
        while times.front().is_some_and(old) {
            times.pop_front();
        }
        if times.len() >= self.limit {
            return false;
        }
        times.push_back(now);
        true
    }
}

/// Who a request came from. nginx is the only way in and always sets
/// `X-Real-IP` itself; everyone shares one address without it.
pub fn client_ip(headers: &HeaderMap) -> IpAddr {
    let address = headers
        .get("x-real-ip")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<IpAddr>().ok())
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |ip| ip.to_canonical());
    match address {
        // One household usually controls a whole /64.
        IpAddr::V6(v6) => {
            let mut parts = v6.segments();
            parts[4..].fill(0);
            IpAddr::V6(parts.into())
        }
        v4 => v4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_slide_per_address() {
        let limiter = Limiter::new(2);
        let (a, b) = ("192.0.2.1".parse().unwrap(), "192.0.2.2".parse().unwrap());
        let now = Instant::now();
        assert!(limiter.allow_at(a, now) && limiter.allow_at(a, now));
        assert!(!limiter.allow_at(a, now));
        assert!(limiter.allow_at(b, now));
        assert!(limiter.allow_at(a, now + WINDOW));
    }

    #[test]
    fn a_household_is_one_address() {
        let ip = |text: &str| {
            let mut headers = HeaderMap::new();
            headers.insert("x-real-ip", text.parse().unwrap());
            client_ip(&headers)
        };
        assert_eq!(ip("2001:db8:1:2:3::4"), ip("2001:db8:1:2:9::9"));
        assert_ne!(ip("2001:db8:1:2::4"), ip("2001:db8:1:3::4"));
        assert_eq!(ip("::ffff:192.0.2.1"), ip("192.0.2.1"));
        assert_eq!(ip("nonsense"), client_ip(&HeaderMap::new()));
    }
}
