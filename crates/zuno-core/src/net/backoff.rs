//! How long to wait after a failed or refused request: exponential growth capped, and the
//! rate-limit headers when the server says when to come back.

use std::time::Duration;

use super::http::Response;

/// `base` doubled once per consecutive failure, at most `cap`.
pub fn delay(base: Duration, failures: u32, cap: Duration) -> Duration {
    base.saturating_mul(1u32 << failures.min(10)).min(cap)
}

/// How long to stay away after `response`, when it says so: `Retry-After`, or the rest of the
/// rate-limit window once the allowance is spent (`403` / `429` with none remaining). A margin of
/// a few seconds covers clock skew.
pub fn rate_limited(response: &Response, now: i64) -> Option<Duration> {
    if let Some(wait) = response.retry_after() {
        return Some(wait + Duration::from_secs(1));
    }
    let limited = matches!(response.status, 403 | 429);
    let window = response.rate_limit().filter(|l| l.remaining == 0)?;
    limited.then(|| Duration::from_secs((window.reset as i64 - now).max(0) as u64 + 5))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn response(status: u16, headers: &[(&str, &str)]) -> Response {
        Response {
            status,
            headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
            body: vec![],
        }
    }

    #[test]
    fn failures_double_the_wait_up_to_the_cap() {
        let (base, cap) = (Duration::from_secs(60), Duration::from_secs(900));
        let waits: Vec<u64> = (0..6).map(|n| delay(base, n, cap).as_secs()).collect();
        assert_eq!(waits, [60, 120, 240, 480, 900, 900]);
        assert_eq!(delay(base, 99, cap), cap);
    }

    #[test]
    fn a_spent_allowance_waits_for_the_reset_and_retry_after_wins() {
        let spent = response(403, &[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1100")]);
        assert_eq!(rate_limited(&spent, 1000), Some(Duration::from_secs(105)));
        assert_eq!(
            rate_limited(&response(200, &[("x-ratelimit-remaining", "0"), ("x-ratelimit-reset", "1100")]), 1000),
            None
        );
        assert_eq!(
            rate_limited(&response(403, &[("x-ratelimit-remaining", "40"), ("x-ratelimit-reset", "1100")]), 1000),
            None
        );
        assert_eq!(rate_limited(&response(429, &[("retry-after", "30")]), 0), Some(Duration::from_secs(31)));
        assert_eq!(rate_limited(&response(500, &[]), 0), None);
    }
}
