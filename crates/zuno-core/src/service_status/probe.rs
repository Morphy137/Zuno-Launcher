//! Judging one of the user's own URLs: the expected status code, the time it took and, when set,
//! a keyword the page must contain.

use std::time::Duration;

use super::{Health, Reading};
use crate::{
    net::http::{self, Error, Method, Request, Response},
    widgets::service_status::{Method as CheckMethod, UrlCheck},
};

/// The request a check sends.
pub fn request(check: &UrlCheck) -> Request {
    let mut request = Request::get(check.url.trim())
        .with_method(match check.method {
            CheckMethod::Get => Method::Get,
            CheckMethod::Head => Method::Head,
        })
        .timeout(Duration::from_secs(u64::from(check.timeout_secs.clamp(1, 60))))
        .header("User-Agent", "Zuno-Status");
    // A keyword needs the body, whatever the method says.
    if !check.contains.is_empty() {
        request.method = Method::Get;
    }
    request
}

/// The reading for the answer (or failure) of a check that took `latency`.
pub fn judge(check: &UrlCheck, answer: &Result<Response, Error>, latency: Duration, now: i64) -> Reading {
    let latency_ms = u32::try_from(latency.as_millis()).unwrap_or(u32::MAX);
    let (health, status_code) = match answer {
        Ok(response) => {
            let status_ok = response.status == check.expect_status;
            let keyword_ok = check.contains.is_empty() || response.text().contains(&check.contains);
            (if status_ok && keyword_ok { Health::Up } else { Health::Down }, Some(response.status))
        }
        Err(_) => (Health::Down, Some(0)),
    };
    Reading { health, latency_ms: Some(latency_ms), status_code, checked_at: now, ..Reading::default() }
}

/// Runs the check now (blocking).
pub fn run(check: &UrlCheck, now: i64) -> Reading {
    let started = std::time::Instant::now();
    let answer = http::send(&request(check));
    judge(check, &answer, started.elapsed(), now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(expect: u16, contains: &str) -> UrlCheck {
        UrlCheck {
            url: "https://my-site.dev".into(),
            expect_status: expect,
            contains: contains.into(),
            ..UrlCheck::default()
        }
    }

    fn answer(status: u16, body: &str) -> Result<Response, Error> {
        Ok(Response { status, headers: vec![], body: body.as_bytes().to_vec() })
    }

    #[test]
    fn the_status_and_the_keyword_decide() {
        let ms = Duration::from_millis(142);
        let judged = |c: &UrlCheck, a: &Result<Response, Error>| judge(c, a, ms, 7);
        let up = judged(&check(200, ""), &answer(200, "x"));
        assert_eq!((up.health, up.latency_ms, up.status_code, up.checked_at), (Health::Up, Some(142), Some(200), 7));
        assert_eq!(judged(&check(200, ""), &answer(503, "x")).health, Health::Down);
        assert_eq!(judged(&check(301, ""), &answer(301, "")).health, Health::Up);
        assert_eq!(judged(&check(200, "Welcome"), &answer(200, "<h1>Welcome</h1>")).health, Health::Up);
        assert_eq!(judged(&check(200, "Welcome"), &answer(200, "Maintenance")).health, Health::Down);
        let failed = judged(&check(200, ""), &Err(Error::Timeout));
        assert_eq!((failed.health, failed.status_code), (Health::Down, Some(0)));
    }

    #[test]
    fn a_keyword_forces_get_and_the_timeout_is_clamped() {
        let mut c = check(200, "ok");
        c.method = CheckMethod::Head;
        c.timeout_secs = 0;
        let r = request(&c);
        assert_eq!((r.method, r.timeout), (Method::Get, Duration::from_secs(1)));
        c.contains.clear();
        c.timeout_secs = 500;
        let r = request(&c);
        assert_eq!((r.method, r.timeout), (Method::Head, Duration::from_secs(60)));
    }
}
