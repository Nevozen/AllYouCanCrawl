//! Test/benchmark only. The origin is always the listener created here.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use aycc_engine::{Allowance, Failure, Response, Transport};
use aycc_store::{Conditional, Reply};

mod spider;

#[derive(Clone, Copy, Debug)]
pub enum Method {
    Minimal,
    Spider,
}

pub struct Local {
    // Release pooled connections before joining the server thread.
    client: Client,
    server: Server,
}

enum Client {
    Minimal(ureq::Agent),
    Spider(Box<spider::Adapter>),
}

impl Local {
    pub fn new(
        method: Method,
        respond: impl Fn(u32) -> (u16, String) + Send + 'static,
    ) -> io::Result<Self> {
        Self::versioned(method, move |page| {
            let (status, body) = respond(page);
            (status, body, None)
        })
    }

    pub fn versioned(
        method: Method,
        respond: impl Fn(u32) -> (u16, String, Option<String>) + Send + 'static,
    ) -> io::Result<Self> {
        let client = match method {
            Method::Minimal => Client::Minimal(
                ureq::Agent::config_builder()
                    .proxy(None)
                    .max_redirects(0)
                    .max_redirects_will_error(false)
                    .http_status_as_error(false)
                    .build()
                    .into(),
            ),
            Method::Spider => Client::Spider(Box::new(spider::Adapter::new()?)),
        };
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let addr = listener.local_addr()?;
        let state = Arc::new(State::default());
        let worker = Arc::clone(&state);
        let handle = thread::spawn(move || {
            for stream in listener.incoming() {
                if worker.stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = stream else { break };
                let _ = serve(stream, &worker, &respond);
            }
        });
        Ok(Self {
            client,
            server: Server {
                addr,
                state,
                handle: Some(handle),
            },
        })
    }

    pub fn requests(&self) -> u64 {
        self.server.state.requests.load(Ordering::Relaxed)
    }

    pub fn traffic(&self) -> (u64, u64) {
        let state = &self.server.state;
        (
            state.sent.load(Ordering::Relaxed),
            state.received.load(Ordering::Relaxed),
        )
    }

    pub fn payload(&self) -> u64 {
        self.server.state.payload.load(Ordering::Relaxed)
    }

    pub fn not_modified(&self) -> u64 {
        self.server.state.not_modified.load(Ordering::Relaxed)
    }
}

impl Transport for Local {
    fn get(&mut self, page: u32, remaining: Allowance) -> Result<Response, Failure> {
        Ok(self.request(page, remaining, None)?.response)
    }
}

impl Conditional for Local {
    fn request(
        &mut self,
        page: u32,
        remaining: Allowance,
        if_none_match: Option<&str>,
    ) -> Result<Reply, Failure> {
        let url = format!("http://{}/page/{page}", self.server.addr);
        match &mut self.client {
            Client::Spider(adapter) => Ok(Reply {
                response: adapter.get(&url, remaining)?,
                cacheable_etag: None,
            }),
            Client::Minimal(agent) => {
                let mut request = agent.get(&url);
                if let Some(tag) = if_none_match {
                    request = request.header("If-None-Match", tag);
                }
                let mut response = request
                    .config()
                    .timeout_global(Some(remaining.time))
                    .build()
                    .call()
                    .map_err(|_| Failure::Transport)?;
                let mut body = Vec::new();
                response
                    .body_mut()
                    .as_reader()
                    .take(remaining.bytes.saturating_add(1))
                    .read_to_end(&mut body)
                    .map_err(|_| Failure::Transport)?;
                let headers = response.headers();
                let cacheable_etag =
                    if headers.contains_key("cache-control") || headers.contains_key("vary") {
                        None
                    } else {
                        headers
                            .get("etag")
                            .and_then(|value| value.to_str().ok())
                            .map(str::to_owned)
                    };
                Ok(Reply {
                    response: Response {
                        status: response.status().as_u16(),
                        body,
                    },
                    cacheable_etag,
                })
            }
        }
    }
}

#[derive(Default)]
struct State {
    requests: AtomicU64,
    sent: AtomicU64,
    received: AtomicU64,
    payload: AtomicU64,
    not_modified: AtomicU64,
    stop: AtomicBool,
}

struct Server {
    addr: SocketAddr,
    state: Arc<State>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(self.addr);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn serve(
    stream: TcpStream,
    state: &State,
    respond: &impl Fn(u32) -> (u16, String, Option<String>),
) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(3)))?;
    stream.set_nodelay(true)?;
    let mut socket = BufReader::new(stream);
    let mut line = String::new();
    while !state.stop.load(Ordering::Acquire) {
        line.clear();
        if socket.read_line(&mut line)? == 0 {
            break;
        }
        let mut sent = line.len();
        let page = line
            .split_whitespace()
            .nth(1)
            .and_then(|url| url.strip_prefix("/page/"))
            .and_then(|id| id.parse().ok())
            .ok_or(io::ErrorKind::InvalidData)?;
        let mut validator = None;
        loop {
            line.clear();
            if socket.read_line(&mut line)? == 0 {
                return Ok(());
            }
            sent += line.len();
            if line == "\r\n" {
                break;
            }
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("if-none-match")
            {
                validator = Some(value.trim().to_owned());
            }
        }
        state.requests.fetch_add(1, Ordering::Relaxed);
        let (status, body, tag) = respond(page);
        if status == 0 {
            return Ok(());
        }
        if body.len() > 64 * 1024 {
            return Err(io::ErrorKind::InvalidData.into());
        }
        let redirect = if status == 302 {
            "Location: /page/1\r\n"
        } else {
            ""
        };
        let etag = tag
            .as_ref()
            .map(|v| format!("ETag: {v}\r\n"))
            .unwrap_or_default();
        let response = if status == 200 && validator.is_some() && validator == tag {
            state.not_modified.fetch_add(1, Ordering::Relaxed);
            format!("HTTP/1.1 304 Not Modified\r\n{etag}\r\n")
        } else {
            state
                .payload
                .fetch_add(body.len() as u64, Ordering::Relaxed);
            format!(
                "HTTP/1.1 {status} Test\r\n{redirect}{etag}Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        state.sent.fetch_add(sent as u64, Ordering::Relaxed);
        state
            .received
            .fetch_add(response.len() as u64, Ordering::Relaxed);
        socket.get_mut().write_all(response.as_bytes())?;
    }
    Ok(())
}
