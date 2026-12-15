//! Per-address failure limiter for authentication and pairing listeners.

use std::collections::HashMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

struct Entry {
    failures: u32,
    window_start: Instant,
    blocked_until: Option<Instant>,
}

pub struct RateLimiter {
    max_failures: u32,
    window: Duration,
    base_block: Duration,
    max_block: Duration,
    entries: HashMap<IpAddr, Entry>,
}

impl RateLimiter {
    pub fn new(
        max_failures: u32,
        window: Duration,
        base_block: Duration,
        max_block: Duration,
    ) -> Self {
        Self {
            max_failures,
            window,
            base_block,
            max_block,
            entries: HashMap::new(),
        }
    }

    /// Returns how long the address is still blocked, if at all.
    pub fn retry_after(&mut self, ip: IpAddr) -> Option<Duration> {
        let now = Instant::now();
        let entry = self.entries.get_mut(&ip)?;
        if let Some(until) = entry.blocked_until {
            if until > now {
                return Some(until - now);
            }
            entry.blocked_until = None;
            entry.failures = 0;
            entry.window_start = now;
            return None;
        }
        if now.duration_since(entry.window_start) > self.window {
            self.entries.remove(&ip);
        }
        None
    }

    /// Record a failed attempt. Returns the new block duration if one started.
    pub fn failure(&mut self, ip: IpAddr) -> Duration {
        let now = Instant::now();
        let entry = self.entries.entry(ip).or_insert_with(|| Entry {
            failures: 0,
            window_start: now,
            blocked_until: None,
        });
        if now.duration_since(entry.window_start) > self.window {
            entry.failures = 0;
            entry.window_start = now;
        }
        entry.failures = entry.failures.saturating_add(1);
        if entry.failures >= self.max_failures {
            let over = entry.failures - self.max_failures;
            let factor = 1u32.checked_shl(over.min(10)).unwrap_or(u32::MAX);
            let block = self.base_block.saturating_mul(factor).min(self.max_block);
            entry.blocked_until = Some(now + block);
            block
        } else {
            Duration::ZERO
        }
    }

    pub fn success(&mut self, ip: IpAddr) {
        self.entries.remove(&ip);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_failures_and_clears_on_success() {
        let ip: IpAddr = "192.168.1.20".parse().unwrap();
        let mut limiter = RateLimiter::new(
            3,
            Duration::from_secs(60),
            Duration::from_secs(2),
            Duration::from_secs(30),
        );
        assert!(limiter.retry_after(ip).is_none());
        assert_eq!(limiter.failure(ip), Duration::ZERO);
        assert_eq!(limiter.failure(ip), Duration::ZERO);
        assert_eq!(limiter.failure(ip), Duration::from_secs(2));
        assert!(limiter.retry_after(ip).is_some());
        limiter.success(ip);
        assert!(limiter.retry_after(ip).is_none());
    }
}
