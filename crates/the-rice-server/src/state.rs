use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sqlx::PgPool;

use crate::config::ServerConfig;
use crate::services::broadcaster::SyncBroadcaster;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub config: Arc<ServerConfig>,
    pub broadcaster: Arc<SyncBroadcaster>,
    pub auth_limiter: Arc<RateLimiter>,
    pub public_qr_limiter: Arc<RateLimiter>,
}

impl AppState {
    pub fn new(pool: PgPool, config: ServerConfig) -> Self {
        let auth_limiter = RateLimiter::new(
            config.auth_rate_limit_max,
            Duration::from_secs(config.auth_rate_limit_window_secs),
        );
        let public_qr_limiter = RateLimiter::new(
            config.public_qr_rate_limit_max,
            Duration::from_secs(config.public_qr_rate_limit_window_secs),
        );
        Self {
            pool,
            config: Arc::new(config),
            broadcaster: Arc::new(SyncBroadcaster::new()),
            auth_limiter: Arc::new(auth_limiter),
            public_qr_limiter: Arc::new(public_qr_limiter),
        }
    }
}

/// Lightweight in-memory sliding-window rate limiter for auth endpoints.
#[derive(Debug)]
pub struct RateLimiter {
    max_requests: u32,
    window: Duration,
    buckets: Mutex<HashMap<String, VecDeque<Instant>>>,
}

impl RateLimiter {
    pub fn new(max_requests: u32, window: Duration) -> Self {
        Self {
            max_requests,
            window,
            buckets: Mutex::new(HashMap::new()),
        }
    }

    pub fn check(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut buckets = self.buckets.lock().expect("rate limiter lock poisoned");
        // Periodic cleanup to prevent unbounded growth under attack
        if buckets.len() > 4096 {
            buckets.retain(|_, q| {
                while let Some(&front) = q.front() {
                    if now.duration_since(front) >= self.window {
                        q.pop_front();
                    } else {
                        break;
                    }
                }
                !q.is_empty()
            });
        }
        let q = buckets.entry(key.to_string()).or_default();
        while let Some(&front) = q.front() {
            if now.duration_since(front) >= self.window {
                q.pop_front();
            } else {
                break;
            }
        }
        if q.len() >= self.max_requests as usize {
            return false;
        }
        q.push_back(now);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_rate_limiter_enforces_window() {
        let rl = RateLimiter::new(2, Duration::from_secs(60));
        assert!(rl.check("user-a"));
        assert!(rl.check("user-a"));
        assert!(!rl.check("user-a"));
        assert!(rl.check("user-b"));
    }
}
