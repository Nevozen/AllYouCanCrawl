use std::env;
use std::io::{ErrorKind, Read};
use std::net::IpAddr;
use std::time::{Duration, Instant, SystemTime};

use aycc_core::{Limits, SourceMode, Usage};
use chrono::{DateTime, FixedOffset, NaiveDateTime, Utc};
use serde::Deserialize;
use ureq::Agent;
use ureq::config::{Config, IpFamily};
use ureq::http::Uri;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

use super::{Columns, DAYS, DailySchema, Error, Forecast, ZONE, validate};

const ENDPOINT: &str = "https://my.meteoblue.com/packages/basic-day";
const LIMITS: Limits = Limits {
    max_requests: 1,
    max_bytes: 256 * 1024,
    max_concurrency: 1,
    max_duration: Duration::from_secs(10),
};

#[derive(Debug)]
struct ProviderDns;

fn public_address(ip: IpAddr) -> bool {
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
            (100, 64..=127, _) | (198, 18..=19, _) | (192, 0, 0)
        )
}

impl Resolver for ProviderDns {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        if uri.host() != Some("my.meteoblue.com") || uri.scheme_str() != Some("https") {
            return Err(ureq::Error::HostNotFound);
        }
        // Check the actual addresses handed to the connector; do not resolve twice.
        let addresses = DefaultResolver::default().resolve(uri, config, timeout)?;
        if addresses
            .iter()
            .any(|a| !public_address(a.ip()) || a.port() != 443)
        {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(addresses)
    }
}

fn config(timeout: Duration) -> Config {
    let tls = TlsConfig::builder()
        .provider(TlsProvider::NativeTls)
        .root_certs(RootCerts::PlatformVerifier)
        .build();
    Agent::config_builder()
        .tls_config(tls)
        .proxy(None)
        .ip_family(IpFamily::Ipv4Only)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_global(Some(timeout))
        .timeout_connect(Some(Duration::from_secs(3)))
        .user_agent("AllYouCanCrawl/0.1")
        .build()
}

/// Fetch only the authorized basic-day package. Never retry or substitute a fixture.
pub fn live() -> Result<Forecast, Error> {
    let key = env::var("METEOBLUE_API_KEY").map_err(|_| Error::MissingKey)?;
    if key.trim().is_empty() {
        return Err(Error::MissingKey);
    }
    let agent = Agent::with_parts(
        config(LIMITS.max_duration),
        DefaultConnector::default(),
        ProviderDns,
    );
    fetch(&agent, ENDPOINT, &key, SystemTime::now)
}

fn fetch(
    agent: &Agent,
    endpoint: &str,
    key: &str,
    clock: impl FnOnce() -> SystemTime,
) -> Result<Forecast, Error> {
    let started = Instant::now();
    let usage = |bytes| Usage {
        requests: 1,
        bytes,
        peak_concurrency: 1,
        elapsed: started.elapsed(),
    };
    let mut response = agent
        .get(endpoint)
        .query("lat", "21.67")
        .query("lon", "39.15")
        .query("asl", "14")
        .query("tz", ZONE)
        .query("temperatureUnit", "C")
        .query("forecastDays", "7")
        .query("timeformat", "Y-M-D")
        .query("format", "json")
        .query("apikey", key)
        .call()
        .map_err(|error| match error {
            ureq::Error::Timeout(_) => Error::Timeout(usage(0)),
            _ => Error::Transport(usage(0)),
        })?;
    if response.status() != 200 {
        return Err(Error::Status(response.status().as_u16(), usage(0)));
    }
    let mut input = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(LIMITS.max_bytes + 1)
        .read_to_end(&mut input)
        .map_err(|error| match error.kind() {
            ErrorKind::TimedOut | ErrorKind::WouldBlock => {
                Error::Timeout(usage(input.len() as u64))
            }
            _ => Error::Transport(usage(input.len() as u64)),
        })?;
    let usage = usage(input.len() as u64);
    LIMITS.check(usage).map_err(Error::Validation)?;
    decode(&input, clock(), usage)
}

// Unlike the strict synthetic fixture, the package contains other weather variables.
#[derive(Deserialize)]
struct Package {
    metadata: Metadata,
    units: Units,
    data_day: Daily,
}

#[derive(Deserialize)]
struct Metadata {
    latitude: f64,
    longitude: f64,
    height: f64,
    utc_timeoffset: f64,
    modelrun_updatetime_utc: String,
}

#[derive(Deserialize)]
struct Units {
    temperature: String,
    predictability: Option<String>,
}

#[derive(Deserialize)]
struct Daily {
    time: [String; DAYS],
    temperature_max: [Option<f64>; DAYS],
    temperature_min: [Option<f64>; DAYS],
    predictability_class: [Option<f64>; DAYS],
    predictability: Option<[Option<f64>; DAYS]>,
}

fn decode(input: &[u8], captured: SystemTime, usage: Usage) -> Result<Forecast, Error> {
    let package: Package = serde_json::from_slice(input).map_err(|_| Error::Malformed(usage))?;
    let meta = package.metadata;
    let data = package.data_day;
    let invalid = |field| Error::InvalidMetadata { field, usage };
    if (meta.latitude - 21.67).abs() > 0.001
        || (meta.longitude - 39.15).abs() > 0.001
        || meta.height != 14.0
    {
        return Err(invalid("location"));
    }
    if meta.utc_timeoffset != 3.0 {
        return Err(invalid("utc_timeoffset"));
    }
    if package.units.temperature != "C"
        || (data.predictability.is_some()
            && package.units.predictability.as_deref() != Some("percent"))
    {
        return Err(invalid("units"));
    }
    let updated = NaiveDateTime::parse_from_str(&meta.modelrun_updatetime_utc, "%Y-%m-%d %H:%M")
        .map(|time| time.and_utc())
        .or_else(|_| meta.modelrun_updatetime_utc.parse::<DateTime<Utc>>())
        .map_err(|_| invalid("modelrun_updatetime_utc"))?;
    let now = DateTime::<Utc>::from(captured);
    if updated > now || now - updated > chrono::Duration::hours(24) {
        return Err(Error::Stale(usage));
    }
    let zone = FixedOffset::east_opt(3 * 3600).ok_or_else(|| invalid("utc_timeoffset"))?;
    let schema = DailySchema {
        start: now.with_timezone(&zone).date_naive(),
        mode: SourceMode::Live,
        columns: Columns {
            time: data.time,
            temperature_max: data.temperature_max,
            temperature_min: data.temperature_min,
            predictability_class: data.predictability_class,
            predictability_percent: data.predictability,
        },
    };
    validate(schema, captured, Some(updated), LIMITS, usage)
}

#[cfg(test)]
mod tests;
