use std::{collections::HashMap, time::Duration};

use reqwest::header::HeaderMap;
use serde_json::Value;
use tokio::time::Instant;

#[derive(Default)]
pub struct RateLimits {
    deadlines: HashMap<String, Instant>,
    buckets: HashMap<String, String>,
}

impl RateLimits {
    pub fn remaining(&self, method: &str, path: &str, now: Instant) -> Option<Duration> {
        let route = route(method, path);
        [
            Some("global"),
            Some(route.as_str()),
            self.buckets.get(&route).map(String::as_str),
        ]
        .into_iter()
        .flatten()
        .filter_map(|key| self.deadlines.get(key))
        .filter_map(|until| until.checked_duration_since(now))
        .filter(|remaining| !remaining.is_zero())
        .max()
    }

    pub fn observe(
        &mut self,
        method: &str,
        path: &str,
        status: u16,
        headers: &HeaderMap,
        body: &Value,
        now: Instant,
    ) -> Option<Duration> {
        let route = route(method, path);
        if let Some(bucket) = header(headers, "x-ratelimit-bucket") {
            self.buckets
                .insert(route.clone(), format!("bucket:{bucket}"));
        }
        if status != 429 && header(headers, "x-ratelimit-remaining") != Some("0") {
            return None;
        }
        let delay = retry_after(headers, body);
        let global = body.get("global").and_then(Value::as_bool) == Some(true)
            || header(headers, "x-ratelimit-global")
                .is_some_and(|v| v.eq_ignore_ascii_case("true"))
            || header(headers, "x-ratelimit-scope") == Some("global");
        let key = if global {
            "global".to_owned()
        } else {
            self.buckets.get(&route).cloned().unwrap_or(route)
        };
        if let Some(until) = now.checked_add(delay) {
            self.deadlines
                .entry(key)
                .and_modify(|old| *old = (*old).max(until))
                .or_insert(until);
        }
        Some(delay)
    }
}

pub fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name)?.to_str().ok()
}

pub(crate) fn route(method: &str, path: &str) -> String {
    let clean = path.split('?').next().unwrap_or(path);
    let mut segments: Vec<_> = clean.split('/').collect();
    if segments.len() >= 4 && segments.get(1) == Some(&"quests") {
        segments[2] = ":id";
    }
    format!("{method} {}", segments.join("/"))
}

pub fn retry_after(headers: &HeaderMap, body: &Value) -> Duration {
    let body_delay = body
        .get("retry_after")
        .and_then(|v| v.as_f64().or_else(|| v.as_str()?.parse().ok()));
    let seconds = [
        body_delay,
        header(headers, "retry-after").and_then(|v| v.parse().ok()),
        header(headers, "x-ratelimit-reset-after").and_then(|v| v.parse().ok()),
    ]
    .into_iter()
    .flatten()
    .filter(|v| v.is_finite() && *v >= 0.0)
    .filter_map(|v| Duration::try_from_secs_f64(v).ok())
    .max();
    seconds.unwrap_or(Duration::from_secs(60))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn long_enrollment_cooldown_is_a_deadline_and_other_routes_continue() {
        let now = Instant::now();
        let mut limits = RateLimits::default();
        let delay = limits.observe(
            "POST",
            "/quests/one/enroll",
            429,
            &HeaderMap::new(),
            &json!({"retry_after":3000.5}),
            now,
        );
        assert_eq!(delay, Some(Duration::from_millis(3_000_500)));
        assert!(
            limits
                .remaining("POST", "/quests/two/enroll", now + Duration::from_secs(60))
                .is_some()
        );
        assert_eq!(limits.remaining("GET", "/quests/@me", now), None);
        assert_eq!(
            limits.remaining(
                "POST",
                "/quests/two/enroll",
                now + Duration::from_millis(3_000_500)
            ),
            None
        );
    }

    #[test]
    fn shared_bucket_and_global_limits_cover_their_routes() {
        let now = Instant::now();
        let mut limits = RateLimits::default();
        let mut headers = HeaderMap::new();
        headers.insert("x-ratelimit-bucket", "quest-bucket".parse().unwrap());
        limits.observe("GET", "/quests/@me", 200, &headers, &json!({}), now);
        limits.observe(
            "POST",
            "/quests/1/enroll",
            429,
            &headers,
            &json!({"retry_after":30}),
            now,
        );
        assert!(limits.remaining("GET", "/quests/@me", now).is_some());
        limits.observe(
            "POST",
            "/quests/1/enroll",
            429,
            &HeaderMap::new(),
            &json!({"retry_after":90,"global":true}),
            now,
        );
        assert_eq!(
            limits.remaining("GET", "/users/@me", now),
            Some(Duration::from_secs(90))
        );
    }

    #[test]
    fn headers_fallback_and_bad_values_are_bounded() {
        let mut headers = HeaderMap::new();
        headers.insert("retry-after", "120.5".parse().unwrap());
        assert_eq!(
            retry_after(&headers, &json!({"retry_after":5})),
            Duration::from_millis(120_500)
        );
        assert_eq!(
            retry_after(&HeaderMap::new(), &json!({"retry_after":-1})),
            Duration::from_secs(60)
        );
        assert_eq!(
            retry_after(&HeaderMap::new(), &json!({"retry_after":"NaN"})),
            Duration::from_secs(60)
        );
        assert_eq!(
            retry_after(&HeaderMap::new(), &json!({"retry_after":1e300})),
            Duration::from_secs(60)
        );
    }

    #[test]
    fn exhausted_success_headers_prevent_early_retry() {
        let now = Instant::now();
        let mut limits = RateLimits::default();
        let mut headers = HeaderMap::new();
        headers.insert("x-ratelimit-remaining", "0".parse().unwrap());
        headers.insert("x-ratelimit-reset-after", "30.5".parse().unwrap());
        limits.observe("GET", "/quests/@me", 200, &headers, &json!({}), now);
        assert_eq!(
            limits.remaining("GET", "/quests/@me", now),
            Some(Duration::from_millis(30_500))
        );
        assert_eq!(
            limits.remaining("GET", "/quests/@me", now + Duration::from_millis(30_500)),
            None
        );
    }
}
