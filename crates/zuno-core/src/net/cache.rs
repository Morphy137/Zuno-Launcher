//! ETag revalidation for the endpoints that support it: the last answer of each URL is kept with
//! its ETag, sent back as `If-None-Match`, and a `304` hands the kept body back as a `200`. A
//! `304` costs no rate limit on GitHub's API.

use std::collections::HashMap;

use super::http::{Error, Request, Response};

#[derive(Default)]
pub struct Cache {
    entries: HashMap<String, (String, Vec<u8>)>,
}

impl Cache {
    /// Sends `request` through `send` with the kept ETag. `Ok((response, fresh))`: `fresh` is
    /// false when the body is the kept one (the server said nothing changed).
    pub fn fetch(
        &mut self,
        request: Request,
        send: impl FnOnce(&Request) -> Result<Response, Error>,
    ) -> Result<(Response, bool), Error> {
        let key = request.url.clone();
        let etag = self.entries.get(&key).map(|(etag, _)| etag.clone());
        let mut response = send(&request.if_none_match(etag.as_deref()))?;
        if response.not_modified() {
            if let Some((_, body)) = self.entries.get(&key) {
                response.status = 200;
                response.body = body.clone();
                return Ok((response, false));
            }
        } else if response.is_success() {
            match response.etag() {
                Some(etag) => {
                    self.entries.insert(key, (etag.to_string(), response.body.clone()));
                }
                None => {
                    self.entries.remove(&key);
                }
            }
        }
        Ok((response, true))
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, etag: Option<&str>, body: &str) -> Response {
        Response {
            status,
            headers: etag.map(|e| ("ETag".to_string(), e.to_string())).into_iter().collect(),
            body: body.as_bytes().to_vec(),
        }
    }

    #[test]
    fn a_304_returns_the_kept_body_and_a_new_etag_replaces_it() {
        let mut cache = Cache::default();
        let (first, fresh) = cache.fetch(Request::get("u"), |r| {
            assert!(r.headers.is_empty());
            Ok(answer(200, Some("\"a\""), "one"))
        })
        .unwrap();
        assert!(fresh && first.text() == "one");
        let (second, fresh) = cache.fetch(Request::get("u"), |r| {
            assert_eq!(r.headers, [("If-None-Match".to_string(), "\"a\"".to_string())]);
            Ok(answer(304, None, ""))
        })
        .unwrap();
        assert!(!fresh && second.status == 200 && second.text() == "one");
        let (third, _) = cache.fetch(Request::get("u"), |_| Ok(answer(200, Some("\"b\""), "two"))).unwrap();
        assert_eq!(third.text(), "two");
        cache.fetch(Request::get("u"), |r| {
            assert_eq!(r.headers[0].1, "\"b\"");
            Ok(answer(500, None, ""))
        })
        .unwrap();
        assert!(cache.fetch(Request::get("other"), |_| Err(Error::Timeout)).is_err());
    }
}
