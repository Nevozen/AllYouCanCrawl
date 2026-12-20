use std::env;
use std::io::Read;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use aycc_core::Resource;
use aycc_engine::web::Failure;
use parsec::css::SelectorList;
use serde_json::json;

const WORKER: &str = include_str!("render.py");
const ERROR: Failure =
    Failure::Invalid("isolated render failed; check Playwright, Chromium and the wait selector");

pub struct Render {
    wait: Option<String>,
}

impl Render {
    pub fn new(wait: Option<String>) -> Result<Self, Failure> {
        if let Some(css) = &wait
            && (css.len() > 512 || SelectorList::parse(css).is_err())
        {
            return Err(Failure::Invalid("invalid render wait selector"));
        }
        Ok(Self { wait })
    }

    pub(super) fn run(
        &self,
        html: &str,
        timeout: Duration,
        max_bytes: u64,
    ) -> Result<String, Failure> {
        if timeout.is_zero() {
            return Err(Failure::Limit(Resource::Duration));
        }
        let started = Instant::now();
        let limit = max_bytes.min(4 * 1024 * 1024);
        let mut cmd = Command::new(if cfg!(windows) { "python" } else { "python3" });
        cmd.env_clear();
        for name in [
            "PATH",
            "SystemRoot",
            "SystemDrive",
            "ProgramData",
            "WINDIR",
            "USERPROFILE",
            "LOCALAPPDATA",
            "APPDATA",
            "HOME",
            "TEMP",
            "TMP",
            "TMPDIR",
            "LANG",
            "PLAYWRIGHT_BROWSERS_PATH",
        ] {
            if let Some(value) = env::var_os(name) {
                cmd.env(name, value);
            }
        }
        let mut child = cmd
            .args(["-E", "-P", "-c", WORKER])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ERROR)?;
        let input = child.stdin.take().ok_or(ERROR)?;
        let output = child.stdout.take().ok_or(ERROR)?;
        let payload = json!({"html":html, "wait":self.wait, "limit":limit, "timeout":timeout.as_millis().max(1)});
        // Drain both pipes while enforcing a deadline even on a stuck page.
        thread::scope(|scope| {
            let write = scope.spawn(move || serde_json::to_writer(input, &payload));
            let read = scope.spawn(move || {
                let mut bytes = Vec::new();
                output
                    .take(limit + 1)
                    .read_to_end(&mut bytes)
                    .map(|_| bytes)
            });
            let status = loop {
                match child.try_wait() {
                    Ok(Some(status)) => break status,
                    Ok(None) if started.elapsed() < timeout => {
                        thread::sleep(Duration::from_millis(10))
                    }
                    _ => {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(Failure::Limit(Resource::Duration));
                    }
                }
            };
            write.join().map_err(|_| ERROR)?.map_err(|_| ERROR)?;
            let bytes = read.join().map_err(|_| ERROR)?.map_err(|_| ERROR)?;
            if status.code() == Some(3) || bytes.len() as u64 > limit {
                return Err(Failure::Limit(Resource::Bytes));
            }
            if !status.success() || bytes.is_empty() {
                return Err(ERROR);
            }
            String::from_utf8(bytes).map_err(|_| ERROR)
        })
    }
}
