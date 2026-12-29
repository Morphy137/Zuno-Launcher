//! The named pipe between the hook helper and the running Zuno. One connection carries one line
//! each way: the helper's [`super::protocol::Envelope`], then Zuno's [`super::protocol::Reply`].
//! Local clients only; the pipe exists only while the Agents widget is placed.

use std::{
    fs::File,
    io::{BufRead as _, BufReader, Write as _},
    os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE},
        Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX},
        System::Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
            PIPE_UNLIMITED_INSTANCES, PIPE_WAIT, PeekNamedPipe, WaitNamedPipeW,
        },
    },
    core::HSTRING,
};

/// Passes the isolated instance's tag to the helper, so its hooks reach that instance.
pub const PIPE_ARG: &str = "--zuno-pipe";
/// A line longer than this is not an event (tool inputs can hold whole files: 4 MB is plenty).
const LINE_MAX: u64 = 4 << 20;

/// `ZUNO_ISOLATED` of this process (dev runs next to the user's own Zuno).
pub fn isolated_tag() -> Option<String> {
    std::env::var("ZUNO_ISOLATED").ok().filter(|t| !t.is_empty())
}

/// The pipe's name: one per Zuno instance.
pub fn name(tag: Option<&str>) -> String {
    let safe = |t: &str| t.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>();
    match tag {
        Some(tag) => format!(r"\\.\pipe\zuno-agents-{}", safe(tag)),
        None => r"\\.\pipe\zuno-agents".to_string(),
    }
}

/// Reads one line of at most [`LINE_MAX`] bytes.
fn read_line(reader: impl std::io::Read) -> Option<String> {
    let mut line = String::new();
    let mut reader = BufReader::new(reader.take(LINE_MAX));
    reader.read_line(&mut line).ok()?;
    (!line.is_empty()).then_some(line)
}

/// Sends `line` and returns Zuno's reply line. `None` at once when no Zuno listens; `wait` bounds
/// the wait for the reply (`None`: until Zuno answers or goes away).
pub fn request(pipe: &str, line: &str, wait: Option<Duration>) -> Option<String> {
    let mut file = connect(pipe)?;
    file.write_all(line.as_bytes()).ok()?;
    file.flush().ok()?;
    match wait {
        None => read_line(&file),
        Some(wait) => {
            let (tx, rx) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                let _ = tx.send(read_line(&file));
            });
            rx.recv_timeout(wait).ok().flatten()
        }
    }
}

fn connect(pipe: &str) -> Option<File> {
    let open = || std::fs::OpenOptions::new().read(true).write(true).open(pipe);
    let deadline = Instant::now() + Duration::from_millis(500);
    loop {
        match open() {
            Ok(file) => return Some(file),
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32) => {
                // WaitNamedPipe does not reserve the instance. A concurrent hook can take it first.
                let remaining = deadline.saturating_duration_since(Instant::now()).as_millis() as u32;
                if remaining == 0 || !unsafe { WaitNamedPipeW(&HSTRING::from(pipe), remaining) }.as_bool() {
                    return None;
                }
            }
            Err(_) => return None,
        }
    }
}

/// A connection waiting for Zuno's reply. Dropping it unanswered closes the pipe, which the helper
/// reads as "no decision".
pub struct Responder {
    file: File,
}

impl Responder {
    /// The agent may dismiss the prompt or terminate its helper while it waits in the queue.
    pub fn connected(&self) -> bool {
        let handle = HANDLE(self.file.as_raw_handle());
        // The input line has already been consumed and no other thread uses this server handle.
        unsafe { PeekNamedPipe(handle, None, 0, None, None, None) }.is_ok()
    }

    pub fn send(mut self, line: &str) {
        let _ = self.file.write_all(line.as_bytes());
        let _ = self.file.flush();
    }
}

/// The listening side. Dropping it stops accepting connections; open ones finish on their own.
pub struct Server {
    stop: Arc<AtomicBool>,
    pipe: String,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // Wake the accept loop with a connection of our own; it may be between two instances.
        for _ in 0..100 {
            if std::fs::OpenOptions::new().read(true).write(true).open(&self.pipe).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

/// Listens on `pipe` and calls `handle` with each connection's line on its own thread. Fails when
/// the name is taken (another Zuno listens).
pub fn serve(pipe: &str, handle: impl Fn(String, Responder) + Send + Sync + 'static) -> std::io::Result<Server> {
    let first = create(pipe, true)?;
    let stop = Arc::new(AtomicBool::new(false));
    let handle = Arc::new(handle);
    let (name, flag) = (pipe.to_string(), stop.clone());
    std::thread::Builder::new().name("zuno-agents-pipe".into()).spawn(move || {
        let mut next = Some(first);
        while !flag.load(Ordering::SeqCst) {
            let instance = match next.take().map_or_else(|| create(&name, false), Ok) {
                Ok(instance) => instance,
                Err(e) => {
                    eprintln!("agents pipe: {e}");
                    std::thread::sleep(Duration::from_millis(500));
                    continue;
                }
            };
            let raw = HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&instance));
            let connected = unsafe { ConnectNamedPipe(raw, None) };
            let ok =
                connected.is_ok() || connected.as_ref().is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult());
            if flag.load(Ordering::SeqCst) {
                break;
            }
            if !ok {
                continue;
            }
            let handle = handle.clone();
            let _ = std::thread::Builder::new().name("zuno-agents-conn".into()).spawn(move || {
                let file = File::from(instance);
                if let Some(line) = read_line(&file) {
                    handle(line, Responder { file });
                }
            });
        }
    })?;
    Ok(Server { stop, pipe: pipe.to_string() })
}

fn create(pipe: &str, first: bool) -> std::io::Result<OwnedHandle> {
    let mut mode = PIPE_ACCESS_DUPLEX;
    if first {
        // Refuse a name another process already serves.
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let handle = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(pipe),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            None,
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_invalid() {
        return Err(std::io::Error::last_os_error());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(handle.0) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_goes_each_way_and_nobody_listening_is_quick() {
        let pipe = name(Some(&format!("test-{}", std::process::id())));
        let started = std::time::Instant::now();
        assert_eq!(request(&pipe, "{}\n", None), None);
        assert!(started.elapsed() < Duration::from_millis(200));

        let server = serve(&pipe, |line, responder| {
            let reply = if line.contains("ask") { "{\"decision\":\"allow\"}\n" } else { "{}\n" };
            responder.send(reply);
        })
        .unwrap();
        // The name is taken while it serves.
        assert!(serve(&pipe, |_, _| {}).is_err());
        assert_eq!(request(&pipe, "ask\n", None).as_deref(), Some("{\"decision\":\"allow\"}\n"));
        assert_eq!(request(&pipe, "tell\n", Some(Duration::from_secs(2))).as_deref(), Some("{}\n"));
        drop(server);
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(request(&pipe, "ask\n", Some(Duration::from_millis(300))), None);
    }

    #[test]
    fn concurrent_hooks_receive_their_own_replies_in_reverse_order() {
        let pipe = name(Some(&format!("burst-{}", std::process::id())));
        let (tx, rx) = std::sync::mpsc::channel();
        let _server = serve(&pipe, move |line, responder| tx.send((line, responder)).unwrap()).unwrap();
        const COUNT: usize = 12;
        let start = std::sync::Barrier::new(COUNT);
        std::thread::scope(|scope| {
            for i in 0..COUNT {
                let (pipe, start) = (&pipe, &start);
                scope.spawn(move || {
                    let line = format!("{i}\n");
                    start.wait();
                    assert_eq!(request(pipe, &line, Some(Duration::from_secs(5))), Some(line));
                });
            }
            let pending: Vec<_> = (0..COUNT).map(|_| rx.recv_timeout(Duration::from_secs(3)).unwrap()).collect();
            for (line, responder) in pending.into_iter().rev() {
                responder.send(&line);
            }
        });
    }

    #[test]
    fn a_cancelled_hook_can_be_removed_before_its_deadline() {
        let pipe = name(Some(&format!("cancel-{}", std::process::id())));
        let (tx, rx) = std::sync::mpsc::channel();
        let _server = serve(&pipe, move |_, responder| tx.send(responder).unwrap()).unwrap();
        let mut client = connect(&pipe).unwrap();
        client.write_all(b"ask\n").unwrap();
        let responder = rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(responder.connected());
        drop(client);
        assert!(!responder.connected());
    }

    #[test]
    fn an_unanswered_connection_reads_as_no_reply() {
        let pipe = name(Some(&format!("drop-{}", std::process::id())));
        let _server = serve(&pipe, |_, responder| drop(responder)).unwrap();
        assert_eq!(request(&pipe, "x\n", None), None);
    }

    #[test]
    fn isolated_instances_get_their_own_pipe() {
        assert_eq!(name(None), r"\\.\pipe\zuno-agents");
        assert_eq!(name(Some("qa agents")), r"\\.\pipe\zuno-agents-qa-agents");
    }
}
