//! Local quota observations. Only an explicit refresh starts Codex's public app-server.
use std::{
    io::{self, BufRead, BufReader, Read, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::mpsc,
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Agent, store::unix_now};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Limit {
    pub agent: Agent,
    pub used_percent: f64,
    pub window_minutes: u32,
    /// Unix seconds, as reported by the provider.
    pub resets_at: i64,
    pub observed_at: i64,
}

/// Keeps the newest valid sample of each agent and window.
pub(super) fn observe(out: &mut Vec<Limit>, next: Limit) {
    if !(0.0..=100.0).contains(&next.used_percent)
        || next.window_minutes == 0
        || next.observed_at <= 0
        || next.resets_at <= next.observed_at
    {
        return;
    }
    match out.iter_mut().find(|v| v.agent == next.agent && v.window_minutes == next.window_minutes) {
        Some(old) if old.observed_at <= next.observed_at => *old = next,
        None => out.push(next),
        _ => {}
    }
}

/// Prefer the latest sample even if it reports less usage after an early reset.
pub fn merge(out: &mut Vec<Limit>, incoming: impl IntoIterator<Item = Limit>, now: i64) {
    out.retain(|sample| sample.observed_at <= now);
    for sample in incoming {
        if sample.observed_at <= now {
            observe(out, sample);
        }
    }
    out.retain(|sample| now < sample.resets_at);
    out.sort_by_key(|v| (v.agent as u8, v.window_minutes));
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CodexWindow {
    #[serde(alias = "used_percent")]
    used_percent: f64,
    #[serde(alias = "window_minutes")]
    window_duration_mins: u32,
    #[serde(alias = "resets_at")]
    resets_at: i64,
}

pub(super) fn codex_bucket(out: &mut Vec<Limit>, bucket: &Value, observed_at: i64) {
    let id = bucket.get("limitId").or_else(|| bucket.get("limit_id"));
    if id.is_some_and(|id| !id.is_null() && id != "codex") {
        return;
    }
    for key in ["primary", "secondary"] {
        let Some(window) = bucket.get(key) else { continue };
        if let Ok(w) = CodexWindow::deserialize(window) {
            observe(
                out,
                Limit {
                    agent: Agent::Codex,
                    used_percent: w.used_percent,
                    window_minutes: w.window_duration_mins,
                    resets_at: w.resets_at,
                    observed_at,
                },
            );
        }
    }
}

fn codex_result(result: &Value, now: i64) -> Vec<Limit> {
    let mut out = Vec::new();
    let bucket = match result.get("rateLimitsByLimitId").and_then(Value::as_object) {
        Some(buckets) => buckets.get("codex"),
        None => result.get("rateLimits"),
    };
    if let Some(bucket) = bucket {
        codex_bucket(&mut out, bucket, now);
    }
    out
}

fn claude_sample(bytes: &[u8]) -> Vec<Limit> {
    let mut out = Vec::new();
    let Ok(data) = serde_json::from_slice::<Value>(bytes) else { return out };
    let Some(observed_at) = data["observedAt"].as_i64() else { return out };
    for (key, window_minutes) in [("five_hour", 300), ("seven_day", 10080)] {
        let window = &data["rate_limits"][key];
        if let (Some(used_percent), Some(resets_at)) =
            (window["used_percentage"].as_f64(), window["resets_at"].as_i64())
        {
            observe(&mut out, Limit { agent: Agent::ClaudeCode, used_percent, window_minutes, resets_at, observed_at });
        }
    }
    out
}

pub(super) fn claude() -> Vec<Limit> {
    let Some(dir) = crate::catalog::CatalogCache::default_dir() else { return Vec::new() };
    let Ok(file) = std::fs::File::open(dir.join("claude-limits.json")) else { return Vec::new() };
    let mut bytes = Vec::new();
    if file.take(4096).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    claude_sample(&bytes)
}

fn response(reader: &mut impl BufRead, id: u64) -> io::Result<Value> {
    let mut line = String::new();
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let mut reply: Value = serde_json::from_str(&line).map_err(|_| io::ErrorKind::InvalidData)?;
        if reply["id"].as_u64() == Some(id) {
            return reply.get_mut("result").map(Value::take).ok_or_else(|| io::ErrorKind::InvalidData.into());
        }
    }
}

fn request(input: &mut impl Write, output: impl Read) -> io::Result<Value> {
    let mut reader = BufReader::new(output.take(1024 * 1024));
    let init = json!({"method":"initialize","id":1,"params":{"clientInfo":{
        "name":"zuno_launcher","title":"Zuno","version":env!("CARGO_PKG_VERSION")
    }}});
    writeln!(input, "{init}")?;
    input.flush()?;
    response(&mut reader, 1)?;
    writeln!(input, "{}", json!({"method":"initialized","params":{}}))?;
    writeln!(input, "{}", json!({"method":"account/rateLimits/read","id":2}))?;
    input.flush()?;
    response(&mut reader, 2)
}

fn codex_executable() -> io::Result<PathBuf> {
    let path = std::env::var_os("PATH").ok_or(io::ErrorKind::NotFound)?;
    std::env::split_paths(&path)
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("codex.exe"))
        .find(|exe| exe.is_file())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Blocking, for an explicit user action on a worker. Never reads credentials or launches a shell.
pub fn read_codex() -> io::Result<Vec<Limit>> {
    let exe = codex_executable()?;
    let mut command = Command::new(&exe);
    command.current_dir(exe.parent().ok_or(io::ErrorKind::NotFound)?).arg("app-server");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        command.creation_flags(CREATE_NO_WINDOW.0);
    }
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
    let result = (|| {
        let mut input = child.stdin.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let output = child.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().spawn(move || {
            let _ = tx.send(request(&mut input, output));
        })?;
        let reply = rx.recv_timeout(Duration::from_secs(8)).map_err(|_| io::ErrorKind::TimedOut)??;
        Ok(codex_result(&reply, unix_now()))
    })();
    let _ = child.kill();
    let _ = child.wait();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_server_initializes_then_reads_only_the_codex_bucket() {
        let fixture = br#"{"id":1,"result":{"userAgent":"fixture"}}
{"method":"account/rateLimits/updated","params":{}}
{"id":2,"result":{"rateLimits":{"limitId":"spark","primary":{"usedPercent":90,"windowDurationMins":300,"resetsAt":500}},"rateLimitsByLimitId":{"codex":{"primary":{"usedPercent":4.5,"windowDurationMins":300,"resetsAt":400},"secondary":{"usedPercent":1,"windowDurationMins":10080,"resetsAt":600}}}}}
"#;
        let mut sent = Vec::new();
        let result = request(&mut sent, &fixture[..]).unwrap();
        let methods: Vec<String> = std::str::from_utf8(&sent)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["method"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(methods, ["initialize", "initialized", "account/rateLimits/read"]);
        let samples = codex_result(&result, 100);
        assert_eq!(samples.len(), 2);
        assert_eq!(samples[0].used_percent, 4.5);
        assert_eq!(samples[1].window_minutes, 10080);
        assert_eq!(
            serde_json::to_value(samples[0]).unwrap(),
            json!({
                "agent":"codex", "observedAt":100, "usedPercent":4.5, "windowMinutes":300, "resetsAt":400
            })
        );
        assert!(codex_result(&json!({"rateLimits":result["rateLimits"]}), 100).is_empty());
        let unrelated = json!({"rateLimitsByLimitId":{"spark":{}}, "rateLimits":{
            "primary":{"usedPercent":99,"windowDurationMins":300,"resetsAt":400}
        }});
        assert!(codex_result(&unrelated, 100).is_empty());
        assert!(codex_result(&result, 600).is_empty());
        assert!(request(&mut Vec::new(), &br#"{"id":1,"error":{}}"#[..]).is_err());
    }

    #[test]
    fn claude_windows_are_independent_and_never_inferred() {
        for (key, minutes) in [("five_hour", 300), ("seven_day", 10080)] {
            let data = json!({"observedAt":50,"rate_limits":{
                (key):{"used_percentage":0,"resets_at":100},
                "spend_limit":{"used_percentage":33,"resets_at":200}
            }});
            let mut samples = Vec::new();
            merge(&mut samples, claude_sample(data.to_string().as_bytes()), 55);
            assert_eq!(
                samples,
                [Limit {
                    agent: Agent::ClaudeCode,
                    used_percent: 0.,
                    window_minutes: minutes,
                    observed_at: 50,
                    resets_at: 100
                }]
            );
            merge(&mut samples, [], 100);
            assert!(samples.is_empty());
        }
        assert!(claude_sample(br#"{"observedAt":30,"rate_limits":{"five_hour":{"used_percentage":110,"resets_at":80},"seven_day":{"used_percentage":33}}}"#).is_empty());
    }

    #[test]
    fn merging_samples_keeps_the_latest_observation_per_agent_and_window() {
        let old =
            Limit { agent: Agent::Codex, used_percent: 81., window_minutes: 300, observed_at: 100, resets_at: 500 };
        let new = Limit { used_percent: 1., observed_at: 130, ..old };
        let other = Limit { agent: Agent::ClaudeCode, ..old };
        let mut out = vec![new];
        merge(&mut out, [old, other, old], 140);
        assert_eq!(out, [other, new]);
        merge(&mut out, [old], 500);
        assert!(out.is_empty());
    }
}
