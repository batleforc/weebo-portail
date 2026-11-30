//! Calls per minute and per key, in memory, for one process (RFC 0019
//! §6.2: extracted from the portal's `limit.rs` so the operator's webhook
//! shares it). Bounded: at most `MAX_KEYS` windows in memory; past it, a
//! new key is refused until old windows expire.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const WINDOW: Duration = Duration::from_secs(60);
const MAX_KEYS: usize = 10_000;

pub struct RateLimiter {
    windows: Mutex<HashMap<String, (Instant, u32)>>,
    per_minute: u32,
}

impl RateLimiter {
    pub fn per_minute(per_minute: u32) -> Self {
        Self {
            windows: Mutex::default(),
            per_minute,
        }
    }

    /// True when `key` may go on.
    pub fn allow(&self, key: &str, now: Instant) -> bool {
        let mut map = match self.windows.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if map.len() >= MAX_KEYS && !map.contains_key(key) {
            map.retain(|_, (start, _)| now.duration_since(*start) < WINDOW);
            if map.len() >= MAX_KEYS {
                return false;
            }
        }
        let entry = map.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= WINDOW {
            *entry = (now, 0);
        }
        entry.1 = entry.1.saturating_add(1);
        entry.1 <= self.per_minute
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n_per_minute_per_key_then_a_new_window() {
        let limiter = RateLimiter::per_minute(3);
        let t0 = Instant::now();
        for _ in 0..3 {
            assert!(limiter.allow("a", t0));
        }
        assert!(!limiter.allow("a", t0));
        assert!(limiter.allow("b", t0));
        assert!(limiter.allow("a", t0 + WINDOW));
    }
}
