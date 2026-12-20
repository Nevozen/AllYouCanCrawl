//! One explicitly selected public HTTPS origin, one deadline and one robots policy.

use std::fmt;
use std::io::Read;
use std::net::IpAddr;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use aycc_core::{Limits, Resource, Usage};
use robotstxt::DefaultMatcher;
use ureq::config::{Config, IpFamily};
use ureq::http::{HeaderMap, Response, Uri};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};
use ureq::{Agent, Body};
use url::Url;

mod frontier;
pub use frontier::Frontier;

const BOT: &str = "AllYouCanCrawl";
const ROBOTS_LIMIT: u64 = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Invalid(&'static str),
    Field {
        row: usize,
        column: usize,
        reason: &'static str,
    },
    Limit(Resource),
    Status(u16),
    Transport,
    Disallowed,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => f.write_str(reason),
            Self::Field {
                row,
                column,
                reason,
            } => write!(f, "row {row}, column {column}: {reason}"),
            Self::Limit(resource) => write!(f, "{resource:?} limit exceeded"),
            Self::Status(status) => write!(f, "HTTP {status}; stopped without retry"),
            Self::Transport => f.write_str("public HTTPS request failed"),
            Self::Disallowed => f.write_str("request outside scope or denied by robots.txt"),
        }
    }
}

impl std::error::Error for Failure {}

pub fn target(input: &str) -> Result<Url, Failure> {
    let invalid = Failure::Invalid("expected a public HTTPS URL without credentials on port 443");
    if input.len() > 4096 || input.contains(['\\', '\r', '\n', '\t']) {
        return Err(invalid);
    }
    let mut url = Url::parse(input).map_err(|_| invalid)?;
    let domain = url.domain().ok_or(invalid)?;
    if url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || !domain.contains('.')
        || domain.ends_with('.')
        || [".localhost", ".local", ".internal", ".home.arpa"]
            .iter()
            .any(|s| domain.ends_with(s))
    {
        return Err(invalid);
    }
    url.set_fragment(None);
    Ok(url)
}

/// Only return addresses that may be handed directly to the HTTPS connector.
pub fn public_address(ip: IpAddr) -> bool {
    let IpAddr::V4(ip) = ip else { return false };
    let [a, b, c, _] = ip.octets();
    a != 0
        && a < 224
        && !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && !matches!(
            (a, b, c),
            (100, 64..=127, _) | (198, 18..=19, _) | (192, 0, 0) | (192, 88, 99)
        )
}

#[derive(Debug)]
struct PublicDns(String);

impl Resolver for PublicDns {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        if uri.scheme_str() != Some("https") || uri.host() != Some(&self.0) {
            return Err(ureq::Error::HostNotFound);
        }
        let addresses = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addresses
            .iter()
            .any(|a| a.port() != 443 || !public_address(a.ip()))
        {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addresses)
    }
}

fn https(url: &Url, timeout: Duration, tag: Option<&str>) -> Result<Response<Body>, Failure> {
    let host = url.domain().ok_or(Failure::Disallowed)?;
    let config = Agent::config_builder()
        .tls_config(
            TlsConfig::builder()
                .provider(TlsProvider::NativeTls)
                .root_certs(RootCerts::PlatformVerifier)
                .build(),
        )
        .proxy(None)
        .https_only(true)
        .ip_family(IpFamily::Ipv4Only)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .max_response_header_size(32 * 1024)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(timeout.min(Duration::from_secs(5))))
        .user_agent("AllYouCanCrawl/0.1")
        .build();
    let agent = Agent::with_parts(config, DefaultConnector::default(), PublicDns(host.into()));
    let mut request = agent
        .get(url.as_str())
        .header("Accept-Encoding", "identity");
    if let Some(tag) = tag {
        request = request.header("If-None-Match", tag);
    }
    request.call().map_err(|error| match error {
        ureq::Error::Timeout(_) => Failure::Limit(Resource::Duration),
        _ => Failure::Transport,
    })
}

pub struct Document {
    pub media_type: String,
    pub body: Vec<u8>,
    pub follow: bool,
    pub validator: Option<Validator>,
}

pub struct Validator {
    pub tag: String,
    pub captured_at: SystemTime,
    pub revalidated: bool,
}

pub fn strong_tag(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    (2..=256).contains(&bytes.len())
        && bytes[0] == b'"'
        && bytes[bytes.len() - 1] == b'"'
        && bytes[1..bytes.len() - 1]
            .iter()
            .all(|b| b.is_ascii_graphic() && *b != b'"')
}

fn permitted_tag(headers: &HeaderMap, revalidating: bool) -> Option<&str> {
    for value in headers.get_all("x-robots-tag") {
        if value
            .to_str()
            .ok()?
            .to_ascii_lowercase()
            .contains("noarchive")
        {
            return None;
        }
    }
    if headers.contains_key("vary")
        || headers.contains_key("set-cookie")
        || headers.contains_key("content-range")
        || headers.contains_key("pragma")
    {
        return None;
    }
    let mut public = revalidating && !headers.contains_key("cache-control");
    for value in headers.get_all("cache-control") {
        let value = value.to_str().ok()?;
        if value.contains('"') {
            return None;
        }
        for part in value.split(',') {
            let directive = part.split('=').next()?.trim().to_ascii_lowercase();
            match directive.as_str() {
                "private" | "no-store" | "no-cache" => return None,
                "public" if part.trim().eq_ignore_ascii_case("public") => public = true,
                _ => {}
            }
        }
    }
    let mut tags = headers.get_all("etag").iter();
    let tag = tags.next()?.to_str().ok()?;
    (public && tags.next().is_none() && strong_tag(tag)).then_some(tag)
}

pub fn nofollow(value: &str) -> bool {
    value
        .split(|c: char| c == ',' || c == ':' || c.is_ascii_whitespace())
        .any(|s| s.eq_ignore_ascii_case("nofollow") || s.eq_ignore_ascii_case("none"))
}

type Sender = fn(&Url, Duration, Option<&str>) -> Result<Response<Body>, Failure>;

pub struct Session {
    origin: url::Origin,
    limits: Limits,
    started: Instant,
    usage: Usage,
    policy: Option<String>,
    previous: Option<Instant>,
    delay: Duration,
    send: Sender,
}

impl Session {
    pub fn new(seed: &Url, limits: Limits) -> Self {
        Self {
            origin: seed.origin(),
            limits,
            started: Instant::now(),
            usage: Usage::default(),
            policy: None,
            previous: None,
            delay: Duration::from_millis(500),
            send: https,
        }
    }

    pub fn usage(&self) -> Usage {
        Usage {
            elapsed: self.started.elapsed(),
            ..self.usage
        }
    }

    pub fn remaining(&self) -> Result<Duration, Failure> {
        self.limits
            .max_duration
            .checked_sub(self.started.elapsed())
            .filter(|d| !d.is_zero())
            .ok_or(Failure::Limit(Resource::Duration))
    }

    fn request(
        &mut self,
        url: &Url,
        cap: u64,
        prior: Option<Document>,
    ) -> Result<Document, Failure> {
        if self.limits.max_concurrency == 0 {
            return Err(Failure::Limit(Resource::Concurrency));
        }
        if self.usage.requests >= self.limits.max_requests {
            return Err(Failure::Limit(Resource::Requests));
        }
        let available = self
            .limits
            .max_bytes
            .saturating_sub(self.usage.bytes)
            .min(cap);
        if available == 0 {
            return Err(Failure::Limit(Resource::Bytes));
        }
        if let Some(previous) = self.previous {
            let wait = self.delay.saturating_sub(previous.elapsed());
            if wait >= self.remaining()? {
                return Err(Failure::Limit(Resource::Duration));
            }
            thread::sleep(wait);
        }
        let timeout = self.remaining()?;
        self.usage.requests += 1;
        self.usage.peak_concurrency = 1;
        self.previous = Some(Instant::now());
        let tag = prior
            .as_ref()
            .and_then(|p| p.validator.as_ref())
            .map(|v| v.tag.as_str())
            .filter(|tag| strong_tag(tag));
        let mut response = (self.send)(url, timeout, tag)?;
        let status = response.status().as_u16();
        if status != 200 && !(status == 304 && tag.is_some()) {
            return Err(Failure::Status(status));
        }
        let headers = response.headers();
        if headers
            .get("content-encoding")
            .is_some_and(|v| v != "identity")
        {
            return Err(Failure::Invalid("unsupported content encoding"));
        }
        let follow = headers
            .get_all("x-robots-tag")
            .iter()
            .all(|v| v.to_str().is_ok_and(|text| !nofollow(text)));
        let media_type = headers
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let allowed = permitted_tag(headers, status == 304).map(str::to_owned);
        let mut body = Vec::new();
        let result = response
            .body_mut()
            .as_reader()
            .take(available.saturating_add(1))
            .read_to_end(&mut body);
        self.usage.bytes = self.usage.bytes.saturating_add(body.len() as u64);
        self.remaining()?;
        result.map_err(|_| Failure::Transport)?;
        if body.len() as u64 > available {
            return Err(Failure::Limit(Resource::Bytes));
        }
        if status == 304 {
            if !body.is_empty() || allowed.as_deref() != tag {
                return Err(Failure::Status(304));
            }
            let mut page = prior.ok_or(Failure::Status(304))?;
            if !media_type.is_empty() && media_type != page.media_type {
                return Err(Failure::Status(304));
            }
            if page.body.len() as u64 > available {
                return Err(Failure::Limit(Resource::Bytes));
            }
            self.usage.bytes += page.body.len() as u64;
            page.follow &= follow;
            page.validator
                .as_mut()
                .ok_or(Failure::Status(304))?
                .revalidated = true;
            return Ok(page);
        }
        let noarchive = matches!(media_type.as_str(), "text/html" | "application/xhtml+xml")
            && allowed.is_some()
            && body
                .windows(9)
                .any(|s| s.eq_ignore_ascii_case(b"noarchive"));
        Ok(Document {
            media_type,
            body,
            follow,
            validator: allowed.filter(|_| !noarchive).map(|tag| Validator {
                tag,
                captured_at: SystemTime::now(),
                revalidated: false,
            }),
        })
    }

    fn robots(&mut self, url: &Url) -> Result<String, Failure> {
        let path = url.join("/robots.txt").map_err(|_| Failure::Disallowed)?;
        let rules = match self.request(&path, ROBOTS_LIMIT, None) {
            Err(Failure::Status(404 | 410)) => return Ok(String::new()),
            result => result?,
        };
        let text = String::from_utf8(rules.body).map_err(|_| Failure::Disallowed)?;
        let text = text.trim_start_matches('\u{feff}');
        if text.trim_start().starts_with('<') {
            return Err(Failure::Disallowed);
        }
        // Conservatively use the longest advertised interval across agent groups.
        for line in text.lines() {
            if let Some((name, value)) = line.split('#').next().and_then(|s| s.split_once(':'))
                && name.trim().eq_ignore_ascii_case("crawl-delay")
            {
                let seconds = value.trim().parse().map_err(|_| Failure::Disallowed)?;
                self.delay = self
                    .delay
                    .max(Duration::try_from_secs_f64(seconds).map_err(|_| Failure::Disallowed)?);
            }
        }
        Ok(text.to_owned())
    }

    pub fn get(&mut self, url: &Url) -> Result<Document, Failure> {
        self.revalidate(url, None)
    }

    /// The store must bind the previous representation to this exact URL and variant.
    pub fn revalidate(&mut self, url: &Url, prior: Option<Document>) -> Result<Document, Failure> {
        if url.origin() != self.origin || &target(url.as_str())? != url {
            return Err(Failure::Disallowed);
        }
        if self.policy.is_none() {
            self.policy = Some(self.robots(url)?);
        }
        let policy = self.policy.as_deref().ok_or(Failure::Disallowed)?;
        if !DefaultMatcher::default().one_agent_allowed_by_robots(policy, BOT, url.as_str()) {
            return Err(Failure::Disallowed);
        }
        self.request(url, 4 * 1024 * 1024, prior)
    }
}

#[cfg(test)]
mod tests;
