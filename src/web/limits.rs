//! Limits for the login: the number of Argon2 hashes at the same time, and the
//! number of failed logins for each client.
//!
//! An Argon2 hash uses 64 MiB of memory and approximately 0.3 seconds of CPU time.
//! The login calculates the hash without the database lock. Thus a login does not stop
//! the other requests. These limits stop a client that sends very many logins (for
//! example with unknown usernames, which have no lock in the database).

use std::collections::HashMap;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The maximum number of Argon2 hashes of logins at the same time.
pub const MAX_CONCURRENT_HASHES: usize = 2;
/// The maximum time that a login waits for a free place.
pub const HASH_WAIT: Duration = Duration::from_secs(10);
/// The failed logins that a client can do without a pause.
pub const LOGIN_BURST: u32 = 10;
/// After the burst, a client can do one failed login in this time (10 each minute).
pub const LOGIN_REFILL: Duration = Duration::from_secs(6);
/// Above this number of clients, remove the clients that have all their attempts.
const PRUNE_ABOVE: usize = 256;

/// A semaphore for the Argon2 hashes of logins.
pub struct HashGate {
    active: Mutex<usize>,
    free: Condvar,
    max: usize,
    wait: Duration,
}

/// A place in the [`HashGate`]. The place is free again when the permit is dropped.
pub struct HashPermit<'a>(&'a HashGate);

impl HashGate {
    pub fn new(max: usize, wait: Duration) -> HashGate {
        HashGate { active: Mutex::new(0), free: Condvar::new(), max, wait }
    }

    /// Wait for a free place. `None` if no place is free in the wait time.
    pub fn enter(&self) -> Option<HashPermit<'_>> {
        let active = self.active.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut active, _) = self
            .free
            .wait_timeout_while(active, self.wait, |active| *active >= self.max)
            .unwrap_or_else(PoisonError::into_inner);
        if *active >= self.max {
            return None;
        }
        *active += 1;
        Some(HashPermit(self))
    }
}

impl Default for HashGate {
    fn default() -> HashGate {
        HashGate::new(MAX_CONCURRENT_HASHES, HASH_WAIT)
    }
}

impl Drop for HashPermit<'_> {
    fn drop(&mut self) {
        let mut active = self.0.active.lock().unwrap_or_else(PoisonError::into_inner);
        *active -= 1;
        self.0.free.notify_one();
    }
}

/// The login attempts that a client has (a token bucket).
struct Bucket {
    tokens: f64,
    updated: Instant,
}

/// A limit for the failed logins of each client, for all usernames together. The
/// limit applies also to unknown usernames.
///
/// A login takes one attempt before the hash. A successful login gives it back. Thus
/// only failed logins count.
pub struct LoginLimiter {
    buckets: Mutex<HashMap<String, Bucket>>,
    burst: f64,
    refill: Duration,
}

impl LoginLimiter {
    pub fn new(burst: u32, refill: Duration) -> LoginLimiter {
        LoginLimiter { buckets: Mutex::new(HashMap::new()), burst: f64::from(burst), refill }
    }

    fn refilled(&self, bucket: &Bucket, now: Instant) -> f64 {
        let elapsed = now.saturating_duration_since(bucket.updated).as_secs_f64();
        (bucket.tokens + elapsed / self.refill.as_secs_f64()).min(self.burst)
    }

    /// Take one attempt of the client. `false` if the client has no attempts now.
    pub fn take(&self, client: &str) -> bool {
        let now = Instant::now();
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        if buckets.len() > PRUNE_ABOVE {
            buckets.retain(|_, bucket| self.refilled(bucket, now) < self.burst);
        }
        let bucket = buckets.entry(client.to_string()).or_insert(Bucket { tokens: self.burst, updated: now });
        bucket.tokens = self.refilled(bucket, now);
        bucket.updated = now;
        if bucket.tokens < 1.0 {
            return false;
        }
        bucket.tokens -= 1.0;
        true
    }

    /// Give back the attempt of a successful login.
    pub fn give_back(&self, client: &str) {
        let mut buckets = self.buckets.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(bucket) = buckets.get_mut(client) {
            bucket.tokens = (bucket.tokens + 1.0).min(self.burst);
        }
    }
}

impl Default for LoginLimiter {
    fn default() -> LoginLimiter {
        LoginLimiter::new(LOGIN_BURST, LOGIN_REFILL)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gate_has_a_maximum() {
        let gate = HashGate::new(2, Duration::from_millis(50));
        let first = gate.enter().unwrap();
        let _second = gate.enter().unwrap();
        let started = Instant::now();
        assert!(gate.enter().is_none(), "No place is free");
        assert!(started.elapsed() >= Duration::from_millis(45));
        drop(first);
        assert!(gate.enter().is_some());
    }

    #[test]
    fn a_waiting_login_gets_the_free_place() {
        let gate = std::sync::Arc::new(HashGate::new(1, Duration::from_secs(5)));
        let permit = gate.enter().unwrap();
        let waiting = {
            let gate = gate.clone();
            std::thread::spawn(move || gate.enter().is_some())
        };
        std::thread::sleep(Duration::from_millis(50));
        drop(permit);
        assert!(waiting.join().unwrap());
    }

    #[test]
    fn failed_logins_of_each_client_are_limited() {
        let limiter = LoginLimiter::new(3, Duration::from_secs(3600));
        for _ in 0..3 {
            assert!(limiter.take("192.168.1.66"));
        }
        assert!(!limiter.take("192.168.1.66"));
        // A different client is not affected.
        assert!(limiter.take("192.168.1.20"));
        // A successful login gives its attempt back.
        limiter.give_back("192.168.1.66");
        assert!(limiter.take("192.168.1.66"));
        assert!(!limiter.take("192.168.1.66"));
    }

    #[test]
    fn attempts_come_back_with_time() {
        let limiter = LoginLimiter::new(1, Duration::from_millis(20));
        assert!(limiter.take("a"));
        assert!(!limiter.take("a"));
        std::thread::sleep(Duration::from_millis(30));
        assert!(limiter.take("a"));
    }

    #[test]
    fn full_clients_are_removed() {
        let limiter = LoginLimiter::new(1, Duration::from_millis(1));
        for n in 0..=PRUNE_ABOVE {
            assert!(limiter.take(&format!("10.0.{}.{}", n / 256, n % 256)));
        }
        std::thread::sleep(Duration::from_millis(5));
        assert!(limiter.take("10.9.9.9"));
        assert!(limiter.buckets.lock().unwrap().len() <= 2);
    }
}
