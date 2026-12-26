//! A small HTTP client over WinHTTP (the OS does the TLS, proxy and certificate work, so no HTTP
//! crate and no bundled TLS stack). One process-wide session, one worker thread per request:
//! [`send`] blocks, [`fetch`] returns a future any executor can await.
//!
//! Generic on purpose: GET and POST, headers, a timeout, the status, the body and ETag
//! revalidation (`If-None-Match` → `304`), plus the rate-limit headers APIs answer with.

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex},
    task::{Context, Poll, Waker},
    time::Duration,
};

/// Largest body read unless the request allows more; a bigger answer is an error instead of memory.
pub const MAX_BODY: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Get,
    Head,
    Post,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Head => "HEAD",
            Method::Post => "POST",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
    /// Applies to each phase (resolve, connect, send, receive).
    pub timeout: Duration,
    pub max_body: usize,
}

impl Request {
    pub fn get(url: impl Into<String>) -> Self {
        Self {
            method: Method::Get,
            url: url.into(),
            headers: Vec::new(),
            body: None,
            timeout: Duration::from_secs(15),
            max_body: MAX_BODY,
        }
    }

    pub fn post(url: impl Into<String>, body: Vec<u8>) -> Self {
        Self { method: Method::Post, body: Some(body), ..Self::get(url) }
    }

    pub fn with_method(mut self, method: Method) -> Self {
        self.method = method;
        self
    }

    pub fn header(mut self, name: &str, value: impl Into<String>) -> Self {
        self.headers.push((name.to_string(), value.into()));
        self
    }

    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    pub fn max_body(mut self, bytes: usize) -> Self {
        self.max_body = bytes;
        self
    }

    /// Revalidates a cached answer: the server replies `304` with no body when it is unchanged.
    pub fn if_none_match(self, etag: Option<&str>) -> Self {
        match etag {
            Some(etag) => self.header("If-None-Match", etag),
            None => self,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

/// What an API's rate-limit headers say.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateLimit {
    pub remaining: u64,
    /// Unix seconds when the window resets.
    pub reset: u64,
}

impl Response {
    /// First header named `name` (case-insensitive).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn not_modified(&self) -> bool {
        self.status == 304
    }

    pub fn etag(&self) -> Option<&str> {
        self.header("etag")
    }

    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// `X-RateLimit-Remaining` and `X-RateLimit-Reset`, when both are there.
    pub fn rate_limit(&self) -> Option<RateLimit> {
        Some(RateLimit {
            remaining: self.header("x-ratelimit-remaining")?.trim().parse().ok()?,
            reset: self.header("x-ratelimit-reset")?.trim().parse().ok()?,
        })
    }

    /// `Retry-After` in seconds (the HTTP-date form is not used by the APIs this serves).
    pub fn retry_after(&self) -> Option<Duration> {
        self.header("retry-after")?.trim().parse().ok().map(Duration::from_secs)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Not an `http://` or `https://` URL.
    InvalidUrl,
    Timeout,
    /// The body is larger than [`Request::max_body`].
    TooLarge,
    /// WinHTTP failed with this error code (name resolution, TLS, refused connection...).
    Network(u32),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::InvalidUrl => f.write_str("invalid URL"),
            Error::Timeout => f.write_str("timed out"),
            Error::TooLarge => f.write_str("response too large"),
            Error::Network(code) => write!(f, "network error {code}"),
        }
    }
}

impl std::error::Error for Error {}

/// A URL split the way WinHTTP wants it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Url {
    pub secure: bool,
    pub host: String,
    pub port: u16,
    /// Path and query, starting with `/`.
    pub target: String,
}

/// Splits an `http(s)` URL; userinfo and fragments are dropped.
pub fn parse_url(url: &str) -> Option<Url> {
    let url = url.trim();
    let (secure, rest) = match url.split_once("://")? {
        (scheme, rest) if scheme.eq_ignore_ascii_case("https") => (true, rest),
        (scheme, rest) if scheme.eq_ignore_ascii_case("http") => (false, rest),
        _ => return None,
    };
    let rest = rest.split('#').next().unwrap_or(rest);
    let (authority, target) = match rest.find(['/', '?']) {
        Some(i) if rest.as_bytes()[i] == b'/' => (&rest[..i], rest[i..].to_string()),
        Some(i) => (&rest[..i], format!("/{}", &rest[i..])),
        None => (rest, "/".to_string()),
    };
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') || host.starts_with('[') => (host, port.parse::<u16>().ok()?),
        _ => (authority, if secure { 443 } else { 80 }),
    };
    let host = host.trim_matches(['[', ']']);
    (!host.is_empty() && !host.contains(char::is_whitespace)).then(|| Url {
        secure,
        host: host.to_string(),
        port,
        target,
    })
}

/// Reads a raw header block (`HTTP/1.1 200 OK` and `Name: value` lines).
pub fn parse_headers(raw: &str) -> Vec<(String, String)> {
    raw.lines()
        .skip(1)
        .filter_map(|line| line.split_once(':'))
        .map(|(name, value)| (name.trim().to_string(), value.trim().to_string()))
        .collect()
}

/// The request on a worker thread: awaiting it never blocks the executor.
pub fn fetch(request: Request) -> Fetch {
    let shared = Arc::new(Mutex::new(Slot::default()));
    let worker = shared.clone();
    std::thread::spawn(move || {
        let result = send(&request);
        let mut slot = worker.lock().unwrap_or_else(|e| e.into_inner());
        slot.result = Some(result);
        if let Some(waker) = slot.waker.take() {
            waker.wake();
        }
    });
    Fetch { shared }
}

#[derive(Default)]
struct Slot {
    result: Option<Result<Response, Error>>,
    waker: Option<Waker>,
}

pub struct Fetch {
    shared: Arc<Mutex<Slot>>,
}

impl Future for Fetch {
    type Output = Result<Response, Error>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut slot = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        match slot.result.take() {
            Some(result) => Poll::Ready(result),
            None => {
                slot.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Sends the request and waits for the whole answer.
#[cfg(windows)]
pub fn send(request: &Request) -> Result<Response, Error> {
    native::send(request)
}

#[cfg(not(windows))]
pub fn send(_: &Request) -> Result<Response, Error> {
    Err(Error::Network(0))
}

#[cfg(windows)]
mod native {
    use std::{ffi::c_void, sync::OnceLock, time::Instant};

    use windows::{
        Win32::Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_ADDREQ_FLAG_REPLACE,
            WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DECOMPRESSION, WINHTTP_QUERY_FLAG_NUMBER,
            WINHTTP_QUERY_RAW_HEADERS_CRLF, WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle,
            WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
            WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
        },
        core::{HSTRING, PCWSTR, w},
    };

    use super::{Error, Request, Response, parse_headers, parse_url};

    const ERROR_WINHTTP_TIMEOUT: u32 = 12002;
    /// `WINHTTP_DECOMPRESSION_FLAG_ALL`: gzip and deflate, handled by WinHTTP.
    const DECOMPRESS_ALL: u32 = 3;

    /// An owned WinHTTP handle.
    struct Handle(*mut c_void);

    impl Handle {
        fn new(raw: *mut c_void) -> Result<Self, Error> {
            if raw.is_null() { Err(last_error()) } else { Ok(Self(raw)) }
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: the handle came from WinHTTP and is closed once.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }

    fn last_error() -> Error {
        error_of(windows::core::Error::from_thread())
    }

    fn error_of(error: windows::core::Error) -> Error {
        let code = (error.code().0 as u32) & 0xFFFF;
        if code == ERROR_WINHTTP_TIMEOUT { Error::Timeout } else { Error::Network(code) }
    }

    /// The process-wide session (WinHTTP sessions are thread-safe and keep connections warm).
    fn session() -> Result<*mut c_void, Error> {
        static SESSION: OnceLock<usize> = OnceLock::new();
        if let Some(&raw) = SESSION.get() {
            return Ok(raw as *mut c_void);
        }
        // SAFETY: plain call; the session lives for the whole process, so it is never closed.
        let raw =
            unsafe { WinHttpOpen(w!("Zuno"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0) };
        if raw.is_null() {
            return Err(last_error());
        }
        Ok(*SESSION.get_or_init(|| raw as usize) as *mut c_void)
    }

    pub fn send(request: &Request) -> Result<Response, Error> {
        let url = parse_url(&request.url).ok_or(Error::InvalidUrl)?;
        let session = session()?;
        let millis = i32::try_from(request.timeout.as_millis()).unwrap_or(i32::MAX).max(1);
        let started = Instant::now();

        // SAFETY: every handle is owned by a `Handle` that outlives the calls using it; buffers
        // passed to WinHTTP are alive and sized as stated for the duration of each call.
        unsafe {
            let connection = Handle::new(WinHttpConnect(session, &HSTRING::from(url.host.as_str()), url.port, 0))?;
            let flags = if url.secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) };
            let handle = Handle::new(WinHttpOpenRequest(
                connection.0,
                &HSTRING::from(request.method.as_str()),
                &HSTRING::from(url.target.as_str()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                flags,
            ))?;
            WinHttpSetTimeouts(handle.0, millis, millis, millis, millis).map_err(error_of)?;
            // Best effort: an old WinHTTP simply does not decompress.
            let _ = WinHttpSetOption(Some(handle.0), WINHTTP_OPTION_DECOMPRESSION, Some(&DECOMPRESS_ALL.to_ne_bytes()));

            let mut headers = String::new();
            for (name, value) in &request.headers {
                // A header value never carries a line break (it would split the request).
                if !name.contains(['\r', '\n', ':']) && !value.contains(['\r', '\n']) {
                    headers.push_str(&format!("{name}: {value}\r\n"));
                }
            }
            if !headers.is_empty() {
                let wide: Vec<u16> = headers.encode_utf16().collect();
                WinHttpAddRequestHeaders(handle.0, &wide, WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE)
                    .map_err(error_of)?;
            }

            let body = request.body.as_deref().unwrap_or(&[]);
            let optional = (!body.is_empty()).then(|| body.as_ptr().cast::<c_void>());
            WinHttpSendRequest(handle.0, None, optional, body.len() as u32, body.len() as u32, 0).map_err(error_of)?;
            WinHttpReceiveResponse(handle.0, std::ptr::null_mut()).map_err(error_of)?;

            let mut status = 0u32;
            let mut size = std::mem::size_of::<u32>() as u32;
            WinHttpQueryHeaders(
                handle.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some(std::ptr::from_mut(&mut status).cast()),
                &mut size,
                std::ptr::null_mut(),
            )
            .map_err(error_of)?;

            // The raw header block: first the size, then the text.
            let mut size = 0u32;
            let _ = WinHttpQueryHeaders(
                handle.0,
                WINHTTP_QUERY_RAW_HEADERS_CRLF,
                PCWSTR::null(),
                None,
                &mut size,
                std::ptr::null_mut(),
            );
            let mut raw = vec![0u16; (size as usize / 2).max(1)];
            let headers = if size > 0
                && WinHttpQueryHeaders(
                    handle.0,
                    WINHTTP_QUERY_RAW_HEADERS_CRLF,
                    PCWSTR::null(),
                    Some(raw.as_mut_ptr().cast()),
                    &mut size,
                    std::ptr::null_mut(),
                )
                .is_ok()
            {
                parse_headers(&String::from_utf16_lossy(&raw[..(size as usize / 2).min(raw.len())]))
            } else {
                Vec::new()
            };

            let mut data = Vec::new();
            let mut chunk = vec![0u8; 16 * 1024];
            loop {
                let mut read = 0u32;
                WinHttpReadData(handle.0, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read)
                    .map_err(error_of)?;
                if read == 0 {
                    break;
                }
                data.extend_from_slice(&chunk[..read as usize]);
                if data.len() > request.max_body {
                    return Err(Error::TooLarge);
                }
                // A server that trickles bytes would defeat the per-phase timeout.
                if started.elapsed() > request.timeout * 4 {
                    return Err(Error::Timeout);
                }
            }
            Ok(Response { status: status as u16, headers, body: data })
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use std::{
        io::{Read, Write},
        net::TcpListener,
        sync::mpsc,
        thread,
    };

    use super::*;

    /// Serves one connection with `reply(request text)` and reports the request it saw.
    fn serve(reply: impl FnOnce(&str) -> String + Send + 'static) -> (String, mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (seen, rx) = mpsc::channel();
        thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut buf = vec![0u8; 8192];
            let mut text = String::new();
            // Header block, then as much body as Content-Length announces.
            loop {
                let n = stream.read(&mut buf).unwrap();
                text.push_str(&String::from_utf8_lossy(&buf[..n]));
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end]
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .map(|v| v.trim().parse::<usize>().unwrap())
                        })
                        .unwrap_or(0);
                    if text.len() >= end + 4 + length {
                        break;
                    }
                }
                if n == 0 {
                    break;
                }
            }
            let answer = reply(&text);
            let _ = seen.send(text);
            let _ = stream.write_all(answer.as_bytes());
        });
        (url, rx)
    }

    fn ok(body: &str, extra: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}", body.len())
    }

    #[test]
    fn urls_split_into_host_port_and_target() {
        let u = parse_url("https://api.github.com/graphql?a=1#frag").unwrap();
        assert_eq!(
            (u.secure, u.host.as_str(), u.port, u.target.as_str()),
            (true, "api.github.com", 443, "/graphql?a=1")
        );
        let u = parse_url("http://user:pw@localhost:8080").unwrap();
        assert_eq!((u.secure, u.host.as_str(), u.port, u.target.as_str()), (false, "localhost", 8080, "/"));
        assert_eq!(parse_url("http://example.com?x=1").unwrap().target, "/?x=1");
        assert_eq!(parse_url("HTTPS://Example.com").unwrap().port, 443);
        for bad in ["ftp://x.test", "example.com", "http://", "http://a b/", "https://host:notaport/"] {
            assert!(parse_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn header_blocks_and_rate_limits_are_read() {
        let raw = "HTTP/1.1 200 OK\r\nETag: W/\"abc\"\r\nX-RateLimit-Remaining: 12\r\nx-ratelimit-reset: 1700000000\r\nRetry-After: 30\r\n\r\n";
        let response = Response { status: 200, headers: parse_headers(raw), body: Vec::new() };
        assert_eq!(response.etag(), Some("W/\"abc\""));
        assert_eq!(response.rate_limit(), Some(RateLimit { remaining: 12, reset: 1_700_000_000 }));
        assert_eq!(response.retry_after(), Some(Duration::from_secs(30)));
        assert_eq!(Response::default().rate_limit(), None);
    }

    #[test]
    fn get_sends_headers_and_reads_the_answer() {
        let (url, seen) = serve(|_| ok("{\"a\":1}", "ETag: \"v1\"\r\nX-Test: yes\r\n"));
        let response =
            send(&Request::get(format!("{url}/path?q=1")).header("X-Token", "t").if_none_match(Some("\"v0\"")))
                .unwrap();
        assert!(response.is_success());
        assert_eq!(response.text(), "{\"a\":1}");
        assert_eq!((response.etag(), response.header("x-test")), (Some("\"v1\""), Some("yes")));
        let request = seen.recv().unwrap();
        assert!(request.starts_with("GET /path?q=1 HTTP/1.1"));
        assert!(request.contains("X-Token: t") && request.contains("If-None-Match: \"v0\""));
    }

    #[test]
    fn post_sends_its_body_and_a_304_has_none() {
        let (url, seen) = serve(|_| "HTTP/1.1 304 Not Modified\r\nConnection: close\r\n\r\n".to_string());
        let response =
            send(&Request::post(url, b"{\"query\":1}".to_vec()).header("Content-Type", "application/json")).unwrap();
        assert!(response.not_modified() && response.body.is_empty());
        let request = seen.recv().unwrap();
        assert!(request.starts_with("POST / HTTP/1.1") && request.ends_with("{\"query\":1}"));
    }

    #[test]
    fn a_silent_server_times_out_and_a_closed_port_fails() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let started = std::time::Instant::now();
        let error = send(&Request::get(url).timeout(Duration::from_millis(300))).unwrap_err();
        assert_eq!(error, Error::Timeout);
        assert!(started.elapsed() < Duration::from_secs(5));
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap().port()
        };
        assert!(matches!(
            send(&Request::get(format!("http://127.0.0.1:{port}")).timeout(Duration::from_secs(2))),
            Err(Error::Network(_))
        ));
        assert_eq!(send(&Request::get("nope")).unwrap_err(), Error::InvalidUrl);
    }

    #[test]
    fn fetch_resolves_without_blocking_the_poller() {
        struct Wake(std::thread::Thread);
        impl std::task::Wake for Wake {
            fn wake(self: Arc<Self>) {
                self.0.unpark();
            }
        }
        let (url, _) = serve(|_| ok("hi", ""));
        let mut future = Box::pin(fetch(Request::get(url)));
        let waker = Waker::from(Arc::new(Wake(thread::current())));
        let mut cx = Context::from_waker(&waker);
        let response = loop {
            match future.as_mut().poll(&mut cx) {
                Poll::Ready(r) => break r.unwrap(),
                Poll::Pending => thread::park_timeout(Duration::from_secs(5)),
            }
        };
        assert_eq!(response.text(), "hi");
    }
}
